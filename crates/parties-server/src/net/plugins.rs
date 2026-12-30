//! How the package of a plugin arrives, and how its files go
//! (`docs/architecture/21-plugins.md` section 8).
//!
//! A package comes on an upload stream (`0x02`) as an attachment does. Then:
//!
//! 1. it is read and checked where it lies, in `incoming/`;
//! 2. the world says whether it may be installed;
//! 3. it is put in its place, and the one before is set aside;
//! 4. the world makes a plugin of it, in the database first;
//! 5. the one before stays beside it until the next start, or comes back when
//!    the world refused.
//!
//! At a start the server listens before it has read the packages of the
//! installed plugins, which may be large; until then nothing is done with
//! them ([`read_packages`]).
//!
//! Everything that touches a file runs on threads made for that: neither the
//! world nor the tasks of the connections wait for it. From step 1 on it no
//! longer depends on the connection the package came over.

mod store;

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use parties_plugin_api::manifest::PluginId;
use parties_proto::codes::StreamResetCode;
use parties_proto::limits::CONTENT_HASH_LEN;
use parties_proto::v2;
use parties_transport::{FrameWriter, RecvStream};

use crate::World;
use crate::outcome::RemovedPlugin;
use crate::plugins::Packages;
use crate::storage::StorageError;
use crate::world::PluginTicket;

pub(crate) use store::PluginStore;

use self::store::{Incoming, NotThePackage, check};
use super::command::{Command, HostAction, refused};
use super::files::{Expected, UploadEnd, answer, ask, receive, upload_refused};
use super::{Shared, wall_clock};

/// What is left to do at a start once the server listens.
pub(super) struct ToRead {
    installed: Vec<(PluginId, [u8; CONTENT_HASH_LEN])>,
    gone: Vec<PluginId>,
}

/// Brings the folder of the plugins in order before anybody is served, and
/// says which packages there are to read. When there is none, the world has
/// its plugins already.
pub(super) fn open(
    world: &mut World,
    dir: &Path,
) -> Result<(PluginStore, Option<ToRead>), StorageError> {
    let durable = world.durable();
    let (store, gone) = PluginStore::open(dir, &durable.plugins, &durable.removed_plugins);
    let installed = durable.plugins.values();
    let installed: Vec<_> = installed
        .map(|plugin| (plugin.id.clone(), plugin.sha512))
        .collect();
    if !installed.is_empty() {
        world.read_plugins();
        return Ok((store, Some(ToRead { installed, gone })));
    }
    // Nobody is connected: a failure of the database is all there can be.
    let outcome = world.serve_plugins(Packages::default(), &gone, wall_clock());
    outcome.storage_error.map_or(Ok((store, None)), Err)
}

/// Reads the packages of the installed plugins, one after the other, and
/// tells the world. Ends early when the world does.
pub(super) async fn read_packages(shared: Arc<Shared>, store: PluginStore, to_read: ToRead) {
    let ToRead { installed, gone } = to_read;
    let mut packages = Packages::default();
    for (plugin, sha512) in installed {
        if shared.world.is_closed() {
            return;
        }
        let (store, id) = (store.clone(), plugin.clone());
        match on_disk(move || store.read_installed(&id, &sha512)).await {
            Some(Ok(facts)) => packages.read.push(facts),
            Some(Err(error)) if error.is_lost() => tracing::warn!(
                %plugin,
                %error,
                "the package of a plugin is missing or damaged; the plugin is off until it is installed again"
            ),
            unreadable => {
                let error = unreadable.and_then(Result::err);
                let error = error.map_or_else(
                    || "it stopped half way".to_owned(),
                    |error| error.to_string(),
                );
                tracing::error!(
                    %plugin,
                    error,
                    "the package of a plugin cannot be read; the plugin waits for the next start"
                );
                packages.unreadable.insert(plugin);
            }
        }
    }
    let act: HostAction = Box::new(move |world, now| world.serve_plugins(packages, &gone, now));
    // A world that has ended needs no plugins.
    let _ = shared.world.send(Command::Host { act }).await;
}

/// Runs work on files on a thread for that. `None` when the runtime ends or
/// the work panicked.
async fn on_disk<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(work).await.ok()
}

/// The upload stream of a package, from its bytes to the answer.
pub(super) async fn upload(
    shared: &Arc<Shared>,
    store: PluginStore,
    ticket: PluginTicket,
    writer: &mut FrameWriter<v2::UploadReply>,
    recv: &mut RecvStream,
) {
    let refusals = &shared.counters.transfers_refused;
    let incoming = store.incoming(ticket.number);
    let expected = Expected {
        attachment: None,
        part: incoming.path().to_path_buf(),
        size: ticket.size,
        sha512: ticket.sha512,
    };
    // A package that broke off is announced and sent again from its start:
    // nothing of it is kept.
    match receive(shared, &expected, false, writer, recv).await {
        UploadEnd::Complete => {}
        UploadEnd::Refused(status, code) => {
            refusals.fetch_add(1, Ordering::Relaxed);
            drop((incoming, ticket));
            return answer(writer, recv, &upload_refused(status), code).await;
        }
        UploadEnd::Interrupted | UploadEnd::Cancelled => {
            writer.stream_mut().reset(StreamResetCode::Cancelled);
            recv.stop(StreamResetCode::Cancelled);
            return;
        }
    }
    // A task of its own: a connection that ends now leaves nothing half done.
    let installed = tokio::spawn(install(Arc::clone(shared), store, ticket, incoming)).await;
    let reply = match installed {
        Ok(Ok(plugin)) => v2::UploadReply {
            kind: Some(v2::upload_reply::Kind::Completed(v2::UploadCompleted {
                plugin_id: plugin.to_string(),
                ..v2::UploadCompleted::default()
            })),
        },
        Ok(Err(status)) => {
            refusals.fetch_add(1, Ordering::Relaxed);
            upload_refused(status)
        }
        Err(_) => upload_refused(failed()),
    };
    answer(writer, recv, &reply, StreamResetCode::Cancelled).await;
}

fn failed() -> v2::Status {
    refused(v2::StatusCode::Internal, "the server failed")
}

fn disk_failed(error: &io::Error) -> v2::Status {
    tracing::error!(%error, "a package cannot be put in its place");
    failed()
}

/// Steps 1 to 5. The file and the ticket are gone when this returns.
async fn install(
    shared: Arc<Shared>,
    store: PluginStore,
    ticket: PluginTicket,
    incoming: Incoming,
) -> Result<PluginId, v2::Status> {
    let sha512 = ticket.sha512;
    let checked = on_disk(move || (check(incoming.path(), &sha512), incoming)).await;
    let (facts, incoming) = checked.ok_or_else(failed)?;
    let facts = facts.map_err(|error| match error {
        NotThePackage::Broken(error) => refused(v2::StatusCode::Invalid, &error.to_string()),
        NotThePackage::Folder(_) | NotThePackage::Read(_) | NotThePackage::Hash => {
            tracing::error!(%error, "a package that arrived whole cannot be read back");
            failed()
        }
    })?;
    let plugin = facts.id.clone();
    let (ticket, may) = ask(&shared, |reply| Command::PluginChecked {
        ticket,
        facts: Box::new(facts),
        reply,
    })
    .await
    .ok_or_else(failed)?;
    may?;

    let (place, id) = (store.clone(), plugin.clone());
    let placed = on_disk(move || place.place(&id, &incoming)).await;
    let placed = placed.ok_or_else(failed)?;
    placed.map_err(|error| disk_failed(&error))?;

    let answer = ask(&shared, |reply| Command::PluginPlaced { ticket, reply }).await;
    let (ticket, installed) = answer.unzip();
    let installed = installed.unwrap_or_else(|| Err(failed()));
    if installed.is_err() {
        let taken_back = on_disk(move || store.take_back(&plugin)).await;
        if let Some(Err(error)) = taken_back {
            tracing::error!(%error, "a package that was not installed cannot be removed");
        }
    }
    drop(ticket);
    installed
}

/// Removes the files of a plugin the world forgot, on a thread for that, and
/// tells the world. A failure is made good at the next start.
pub(super) fn remove(shared: &Arc<Shared>, removed: RemovedPlugin) {
    let Some(store) = shared.plugins.clone() else {
        return;
    };
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let RemovedPlugin { plugin, keep_files } = removed;
        match store.remove(&plugin, keep_files) {
            // A world that has ended finds them gone at the next start.
            Ok(()) => {
                let act: HostAction =
                    Box::new(move |world, now| world.plugin_files_gone(&plugin, now));
                let _ = shared.world.blocking_send(Command::Host { act });
            }
            Err(error) => {
                tracing::error!(%plugin, %error, "the files of a removed plugin are still there");
            }
        }
    });
}
