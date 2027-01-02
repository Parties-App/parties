//! How the package of a plugin arrives, and how its files go
//! (`docs/architecture/21-plugins.md` section 8).
//!
//! A package comes on an upload stream (`0x02`) as an attachment does. Then:
//!
//! 1. it is read and checked where it lies, in `incoming/`;
//! 2. the world says whether it may be installed;
//! 3. it is put in its place with its parts, which the clients fetch
//!    ([`super::files::downloads`]), and the one before is set aside;
//! 4. the world makes a plugin of it, in the database first;
//! 5. the one before stays beside it until the next start and its parts go, or
//!    it comes back when the world refused.
//!
//! At a start the server listens before it has read the packages of the
//! installed plugins, which may be large; until then nothing is done with
//! them ([`read_packages`]).
//!
//! A package that comes with the server ([`included`]) is copied to
//! `incoming/` and goes the same way.
//!
//! Everything that touches a file runs on threads made for that: neither the
//! world nor the tasks of the connections wait for it. From step 1 on it no
//! longer depends on the connection the package came over.
//!
//! The plugins that are wanted run in tasks of their own, which one place owns
//! ([`runs`]); [`engine`] compiles and starts them, [`party`] answers what they
//! ask, [`pages`] are what members have open of them, and [`notes`] keeps one
//! that ends the server from doing so for ever.

mod engine;
pub mod included;
mod mending;
mod notes;
pub(super) mod pages;
mod party;
mod runs;
mod store;

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use parties_plugin_api::manifest::PluginId;
pub use parties_plugin_host::{HostOptions, Patience};
use parties_proto::codes::StreamResetCode;
use parties_proto::limits::CONTENT_HASH_LEN;
use parties_proto::v2;
use parties_transport::{FrameWriter, RecvStream};
use tokio::sync::{Mutex, OnceCell, mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use crate::World;
use crate::outcome::{IncludedInstall, Outcome};
use crate::plugins::{Packages, PartyClock, PluginRuns};
use crate::storage::StorageError;
use crate::world::PluginTicket;

use self::engine::Engine;
pub use self::included::IncludedFolder;
use self::mending::{Lacking, mend};
use self::notes::{Found, Notes};
use self::pages::AllPages;
pub(crate) use self::store::PluginStore;
use self::store::{CheckedPackage, Incoming, NotThePackage, check};
use super::command::{Command, HostAction, refused};
use super::files::{Expected, UploadEnd, answer, ask, receive, upload_refused};
use super::{Shared, wall_clock};

/// How often work on a file is tried, and the pause between: on Windows a
/// program that reads a file, as one that looks for viruses does, keeps it for
/// a moment.
const TRIES: usize = 6;
const BETWEEN_TRIES: Duration = Duration::from_millis(200);

/// See [`PluginConfig::mended_after`].
const MENDED_AFTER: Duration = Duration::from_secs(60);

/// How a server runs plugins.
#[derive(Clone, Debug)]
pub struct PluginConfig {
    /// Where they are kept (`plugins/` of the data directory).
    pub dir: PathBuf,
    /// What all of them together may take.
    pub options: HostOptions,
    /// How long one may keep others waiting.
    pub patience: Patience,
    /// How long after the parts of a package could not be written that is tried
    /// again for the first time. Then each wait is twice as long, up to an hour.
    pub mended_after: Duration,
    /// The plugins that come with the server. `None`: there are none.
    pub included: Option<IncludedFolder>,
}

impl PluginConfig {
    /// The plugins in this folder, with what a server gives them when nobody
    /// says otherwise.
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            options: HostOptions::default(),
            patience: Patience::default(),
            mended_after: MENDED_AFTER,
            included: None,
        }
    }
}

/// What the tasks of the server know of the plugins.
#[derive(Debug)]
pub(crate) struct Plugins {
    /// Where they lie.
    pub store: PluginStore,
    /// Which of them the world wants to run: only the last counts.
    pub wanted: watch::Sender<PluginRuns>,
    /// What their open pages have in common.
    pub pages: AllPages,
    /// The one that comes with the server and is to be installed.
    to_install: mpsc::Sender<IncludedInstall>,
}

impl Plugins {
    /// Installs a plugin that comes with the server, beside everything else.
    /// The world hands out one at a time, and only a server that is stopping
    /// does not take it: then nobody is left to hear of it.
    pub fn install_included(&self, included: IncludedInstall) {
        let _ = self.to_install.try_send(included);
    }
}

/// The plugins of a server that has begun to run.
#[derive(Debug)]
pub(super) struct RunningPlugins {
    /// One reads the packages and writes the parts of those that lack them, one
    /// installs what comes with the server.
    files: [JoinHandle<()>; 2],
    keeper: JoinHandle<()>,
    stop: Option<oneshot::Sender<()>>,
}

impl RunningPlugins {
    /// Ends every plugin, all at the same time, and waits until they have.
    pub async fn stop(mut self) {
        for task in &mut self.files {
            task.abort();
            let _ = task.await;
        }
        drop(self.stop.take());
        let _ = (&mut self.keeper).await;
    }
}

impl Drop for RunningPlugins {
    fn drop(&mut self) {
        self.files.iter().for_each(JoinHandle::abort);
        self.keeper.abort();
    }
}

/// What is left to do at a start once the server listens.
pub(super) struct Opened {
    config: PluginConfig,
    wanted: watch::Receiver<PluginRuns>,
    /// `None`: there is no package, and the world has its plugins already.
    to_read: Option<ToRead>,
    to_install: mpsc::Receiver<IncludedInstall>,
    notes: Arc<Notes>,
    store: PluginStore,
    clock: PartyClock,
}

/// The packages to read, and what else the world is told with them.
struct ToRead {
    installed: Vec<(PluginId, [u8; CONTENT_HASH_LEN])>,
    gone: Vec<PluginId>,
    found: Found,
}

/// Brings the folder of the plugins in order before anybody is served.
pub(super) fn open(
    world: &mut World,
    config: PluginConfig,
    max_pages_held: usize,
) -> Result<(Plugins, Opened), StorageError> {
    let durable = world.durable();
    let (store, gone) = PluginStore::open(&config.dir, &durable.plugins, &durable.removed_plugins);
    let (notes, found) = Notes::open(&config.dir, &durable.plugins, wall_clock());
    let installed = durable.plugins.values();
    let installed: Vec<_> = installed
        .map(|plugin| (plugin.id.clone(), plugin.sha512))
        .collect();
    let to_read = if installed.is_empty() {
        // Nobody is connected and nothing runs: a failure of the database is
        // all there can be.
        let outcome = world.serve_plugins(Packages::default(), &gone, wall_clock());
        outcome.storage_error.map_or(Ok(()), Err)?;
        None
    } else {
        world.read_plugins();
        Some(ToRead {
            installed,
            gone,
            found,
        })
    };
    if config.included.is_some() {
        world.read_included_plugins();
    }
    // One clock for what plugins ask and for what clients are told.
    let clock = PartyClock::start(wall_clock());
    world.keep_party_time(clock);
    let (sender, wanted) = watch::channel(PluginRuns::default());
    let (installs, to_install) = mpsc::channel(1);
    let plugins = Plugins {
        store: store.clone(),
        wanted: sender,
        pages: AllPages::new(clock, max_pages_held),
        to_install: installs,
    };
    let opened = Opened {
        config,
        wanted,
        to_read,
        to_install,
        notes: Arc::new(notes),
        store,
        clock,
    };
    Ok((plugins, opened))
}

/// Begins to run the plugins, now that the server listens. None of them is
/// wanted before their packages are read.
pub(super) fn run(shared: &Arc<Shared>, opened: Opened) -> RunningPlugins {
    let Opened {
        config,
        wanted,
        to_read,
        to_install,
        notes,
        store,
        clock,
    } = opened;
    let world = &shared.world;
    let engine = Engine {
        options: config.options,
        patience: config.patience,
        store: store.clone(),
        notes,
        world: world.clone(),
        clock,
        host: OnceCell::new(),
        turn: Arc::new(Mutex::new(())),
    };
    let (stop, stopped) = oneshot::channel();
    RunningPlugins {
        files: [
            tokio::spawn(read_all(
                world.clone(),
                store.clone(),
                to_read,
                config.included,
                config.mended_after,
            )),
            tokio::spawn(included::keep_installing(
                Arc::clone(shared),
                store,
                to_install,
            )),
        ],
        keeper: tokio::spawn(runs::keep(Arc::new(engine), wanted, stopped)),
        stop: Some(stop),
    }
}

/// Reads what is installed. Then it reads what comes with the server, counts
/// the files of the plugins, and tries again to write what could not be written.
/// Each of these may take long or hang with its disk, and none waits for another.
async fn read_all(
    world: mpsc::Sender<Command>,
    store: PluginStore,
    to_read: Option<ToRead>,
    included: Option<IncludedFolder>,
    mended_after: Duration,
) {
    let (plugins, lacking) = match to_read {
        Some(to_read) => read_packages(&world, &store, to_read).await,
        None => Default::default(),
    };
    let including = async {
        if let Some(folder) = included {
            included::read(&world, folder).await;
        }
    };
    let counting = async {
        for plugin in plugins {
            count_files(&world, &store, plugin).await;
        }
    };
    tokio::join!(
        mend(world.clone(), store.clone(), lacking, mended_after),
        including,
        counting
    );
}

/// Reads the packages of the installed plugins, one after the other, and
/// tells the world. Ends early when the world does. Gives all of them, and
/// those whose parts could not be written.
async fn read_packages(
    world: &mpsc::Sender<Command>,
    store: &PluginStore,
    to_read: ToRead,
) -> (Vec<PluginId>, Vec<Lacking>) {
    let ToRead {
        installed,
        gone,
        found,
    } = to_read;
    if found.ended_often {
        tracing::error!(
            "the server ended again and again while plugins ran: all of them are off until they \
             are turned on again"
        );
    }
    let mut packages = Packages {
        ended_preparing: found.ended_preparing,
        ended_often: found.ended_often,
        ..Packages::default()
    };
    let mut lacking = Vec::new();
    let plugins: Vec<_> = installed.iter().map(|(plugin, _)| plugin.clone()).collect();
    for (plugin, sha512) in installed {
        if world.is_closed() {
            return Default::default();
        }
        let (store, id) = (store.clone(), plugin.clone());
        match on_disk(move || store.read_installed(&id, &sha512)).await {
            Some(Ok(read)) => {
                packages.read.push(read.facts);
                if !read.has_parts {
                    lacking.push(Lacking { plugin, sha512 });
                }
            }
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
    let _ = world.send(Command::Host { act }).await;
    (plugins, lacking)
}

/// Counts the files of a plugin and tells the world.
async fn count_files(world: &mpsc::Sender<Command>, store: &PluginStore, plugin: PluginId) {
    let (tell, told) = oneshot::channel();
    let id = plugin.clone();
    let act: HostAction = Box::new(move |world, _| {
        // Whoever gave up needs no number.
        let _ = tell.send(world.plugin_number(&id));
        Outcome::default()
    });
    // A world that has ended drops the question.
    let _ = world.send(Command::Host { act }).await;
    let Ok(Some(number)) = told.await else {
        return;
    };
    let store = store.clone();
    if let Some(Some(size)) = on_disk(move || store.count_files(&plugin)).await {
        let act: HostAction =
            Box::new(move |world, now| world.plugin_folder_counted(number, size, now));
        // A world that has ended wants to know nothing.
        let _ = world.send(Command::Host { act }).await;
    }
}

/// Runs work on files on a thread for that. `None` when the runtime ends or
/// the work panicked.
async fn on_disk<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(work).await.ok()
}

/// The same for work that may only be in the way of another program, and is
/// tried [`TRIES`] times before its error counts.
async fn on_disk_patiently<T: Send + 'static, E: Send + 'static>(
    work: impl Fn() -> Result<T, E> + Send + Sync + 'static,
) -> Option<Result<T, E>> {
    let work = Arc::new(work);
    let mut tries = 1;
    loop {
        let work = Arc::clone(&work);
        match on_disk(move || work()).await {
            Some(Err(_)) if tries < TRIES => tries += 1,
            done => return done,
        }
        tokio::time::sleep(BETWEEN_TRIES).await;
    }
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
    let (checked, incoming) = checked.ok_or_else(failed)?;
    let CheckedPackage { facts, parts } = checked.map_err(|error| match error {
        NotThePackage::Broken(error) => v2::Status {
            plugin_package: error.fault().unwrap_or_default().into(),
            ..refused(v2::StatusCode::Invalid, &error.to_string())
        },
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
    let placed = on_disk(move || place.place(&id, &incoming, &parts)).await;
    let placed = placed.ok_or_else(failed)?;
    let placed = placed.map_err(|error| disk_failed(&error))?;

    let answer = ask(&shared, |reply| Command::PluginPlaced { ticket, reply }).await;
    let (ticket, installed) = answer.unzip();
    let installed = installed.unwrap_or_else(|| Err(failed()));
    if installed.is_err() {
        let taken_back = on_disk(move || store.take_back(&plugin, &placed)).await;
        if let Some(Err(error)) = taken_back {
            tracing::error!(%error, "a package that was not installed cannot be removed");
        }
    } else {
        let (place, id) = (store.clone(), plugin.clone());
        let tidied = on_disk_patiently(move || place.replaced(&id, &placed)).await;
        if let Some(Err(error)) = tidied {
            tracing::warn!(%error, "parts of the version before are there until the next start");
        }
        // One that was removed without its files finds them again. However long
        // they take to count, neither the owner nor the next package waits.
        tokio::spawn(async move { count_files(&shared.world, &store, plugin).await });
    }
    drop(ticket);
    installed
}

#[cfg(test)]
mod tests;
