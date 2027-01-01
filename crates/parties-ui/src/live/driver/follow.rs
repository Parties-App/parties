//! Follows the engine: the sessions it has, what each of them says, and the
//! rows it writes to the client database. The clock of the notices ticks
//! here too.
//!
//! What a session says is in memory and is shown at once ([`follow`]). The
//! rows are read by a task of their own ([`keep_rows`]): a reading waits for
//! whatever holds the database, for seconds on a busy machine, and a window
//! that waited with it would show a party as it was. A press would then mean
//! something else than the user sees.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use parties_core::{Change, SessionReader, Update};
use tokio::task::JoinHandle;

use super::super::effect::Outcome;
use super::super::source::SessionKey;
use super::{Input, Shared};
use crate::view_model::ShellModel;

/// Follows the engine and its sessions, and the clock of the notices.
/// Nothing here waits for the client database.
pub(super) async fn follow(shared: Arc<Shared>, model: ShellModel) {
    let Some(engine) = shared.engine() else {
        return;
    };
    let mut reader = engine.state();
    drop(engine);
    let mut stopped = shared.stopped();
    // One watcher per session: it wakes the driver when the session has a
    // new state, and ends with the session.
    let mut watchers: BTreeMap<u32, JoinHandle<()>> = BTreeMap::new();
    sync_watchers(&shared, &model, &mut watchers);
    shared.refresh_sessions(&model);
    loop {
        if *stopped.borrow() {
            break;
        }
        let expiry = shared.next_expiry();
        tokio::select! {
            _ = stopped.changed() => break,
            _ = reader.engine_changed() => {
                sync_watchers(&shared, &model, &mut watchers);
                shared.rows_written.notify_one();
                shared.refresh_sessions(&model);
            }
            () = shared.changed.notified() => shared.refresh_sessions(&model),
            () = shared.timer.notified() => {}
            () = tokio::time::sleep(expiry.unwrap_or(Duration::MAX)), if expiry.is_some() => {
                shared.background(&model, Input::Outcome(Outcome::Tick));
            }
        }
    }
    for watcher in watchers.into_values() {
        watcher.abort();
    }
}

/// Reads the rows of the client database again after the engine changed: it
/// writes a party's record when a session signs in.
///
/// One reading at a time. The wake-up is taken before the reading begins, so
/// a change during it leaves one more reading, however many changes there
/// were: what the engine wrote before it told of a change is read, and no
/// readings pile up behind a database that is held.
pub(super) async fn keep_rows(shared: Arc<Shared>, model: ShellModel) {
    let mut stopped = shared.stopped();
    loop {
        if *stopped.borrow() {
            break;
        }
        let reading = async {
            shared.rows_written.notified().await;
            shared.reload_rows(&model, false).await;
            shared.refresh_sessions(&model);
        };
        tokio::select! {
            _ = stopped.changed() => break,
            () = reading => {}
        }
    }
}

/// Starts a watcher for each session that has none, and ends those of the
/// sessions that are gone.
fn sync_watchers(
    shared: &Arc<Shared>,
    model: &ShellModel,
    watchers: &mut BTreeMap<u32, JoinHandle<()>>,
) {
    let Some(engine) = shared.engine() else {
        return;
    };
    let reader = engine.state();
    let sessions = engine.sessions();
    watchers.retain(|key, watcher| {
        let alive = sessions.iter().any(|id| id.get() == *key) && !watcher.is_finished();
        if !alive {
            watcher.abort();
        }
        alive
    });
    for id in sessions {
        if watchers.contains_key(&id.get()) {
            continue;
        }
        let Some(session) = reader.session(id) else {
            continue;
        };
        let watcher = watch_session(Arc::clone(shared), model.clone(), id.get(), session);
        watchers.insert(id.get(), tokio::spawn(watcher));
    }
}

/// Wakes the driver whenever the session `key` has news, until it ends.
async fn watch_session(
    shared: Arc<Shared>,
    model: ShellModel,
    key: u32,
    mut session: SessionReader,
) {
    // The round-trip time is not part of the state: it has its own, slower,
    // news.
    let mut diagnostics = session.clone();
    // So have the statistics of the video.
    let mut video = session.clone();
    // A picture that arrived is not part of the state either, and neither is
    // why a share ended: the changes name both.
    let mut changes = session.changes();
    loop {
        tokio::select! {
            state = session.changed() => {
                if state.is_none() {
                    break;
                }
            }
            measured = diagnostics.voice_diagnostics_changed() => {
                if measured.is_none() {
                    break;
                }
            }
            sample = video.video_diagnostics_changed() => match sample {
                // A turn only while somebody reads them.
                Some(sample) => {
                    if !shared.video_sampled(&model, key, &sample) {
                        continue;
                    }
                }
                None => break,
            },
            update = changes.next() => match update {
                Some(Update::Batch(batch)) => {
                    let mut arrived = false;
                    for change in batch.changes.iter() {
                        arrived |= take_change(&shared, &model, key, change);
                    }
                    // Everything else of a batch is in the state, which has
                    // its own news.
                    if !arrived {
                        continue;
                    }
                }
                Some(Update::Resync) => {
                    shared.pictures_missed();
                    // A file may have arrived unheard.
                    shared.preview_arrived.notify_one();
                }
                None => break,
            },
        }
        shared.changed.notify_one();
    }
    // The last state of a session that ended is news too.
    shared.changed.notify_one();
}

/// Takes what the state of the session `key` does not say. Whether a picture
/// arrived, which the next turn shows.
fn take_change(shared: &Arc<Shared>, model: &ShellModel, key: u32, change: &Change) -> bool {
    let outcome = match change {
        Change::Picture(hash) => {
            shared.picture_arrived(hash);
            return true;
        }
        // The task that makes the pictures of images asks for the file again.
        Change::Inline(_) => {
            shared.preview_arrived.notify_one();
            return false;
        }
        // Said once, here: the state only says that it is gone.
        Change::ShareEnded { kind, reason } => Outcome::ShareEnded {
            kind: *kind,
            reason: reason.clone(),
        },
        Change::MusicEnded { reason } => Outcome::MusicEnded {
            reason: reason.clone(),
        },
        // So is who took the user out of their room.
        Change::LeftRoom {
            name,
            to,
            cause,
            shares,
            ..
        } => Outcome::LeftRoom {
            session: SessionKey(key),
            room: name.clone(),
            to: *to,
            cause: *cause,
            shares: shares.clone(),
        },
        // And who ended something for everybody.
        Change::ActivityEnded { activity, by } => Outcome::ActivityEnded {
            session: SessionKey(key),
            activity: Arc::clone(activity),
            by: *by,
        },
        _ => return false,
    };
    shared.background(model, Input::Outcome(outcome));
    false
}

/// Follows what the engine keeps of pictures on disk: a turn reads it
/// when it changed, and only while the page that shows it is in view. An
/// engine that keeps nothing on disk has nothing to follow.
pub(super) async fn follow_kept(shared: Arc<Shared>, model: ShellModel) {
    let Some(mut kept) = shared
        .engine()
        .and_then(|engine| engine.picture_cache().watch())
    else {
        return;
    };
    let mut stopped = shared.stopped();
    loop {
        if *stopped.borrow() {
            break;
        }
        tokio::select! {
            _ = stopped.changed() => break,
            changed = kept.changed() => {
                if changed.is_err() {
                    break;
                }
                if shared.kept_shown.load(Ordering::Acquire) {
                    shared.background(&model, Input::Refresh);
                }
            }
        }
    }
}
