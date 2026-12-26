//! Keeps the streams the user watches watched in the engine, and no other
//! ([`keep_streams`]): always the latest wish
//! ([`stream_wishes`](super::super::route::stream_wishes)).
//!
//! Each stream has a task of its own ([`follow_stream`]), which asks for it,
//! waits for the party to confirm, turns its pictures off and on as they go
//! out of view and come back, and gives it back in the end. So the calls
//! about one stream never overtake each other, and a party that is slow to
//! confirm one keeps no other waiting. There are at most `MAX_SHOWN_STREAMS`
//! of them (in `limits`): one for each wish, and a stream that comes waits
//! until those that go were given back.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use lurq::core::effect::Effect as Watch;
use parties_core::VideoError;
use tokio::sync::watch;
use tokio::task::{Id, JoinSet};

use super::super::effect::{Outcome, StreamKey};
use super::super::route::StreamWish;
use super::{Input, Shared};
use crate::model::StreamName;
use crate::view_model::ShellModel;

/// The streams whose pictures the engine is asked for right now, and which
/// time of asking it is for each: a stream whose pictures were given back
/// and asked for again is the same stream of another round, with another
/// picture slot. The pictures of a stream are read only while it is here, so
/// the last picture from before a pause is never drawn as the first one
/// after it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct AskedStreams {
    streams: BTreeMap<StreamKey, u64>,
    rounds: u64,
}

impl AskedStreams {
    /// Which time of asking for `stream` this is; `None` for one whose
    /// pictures nobody asks for.
    pub(super) fn round(&self, stream: StreamKey) -> Option<u64> {
        self.streams.get(&stream).copied()
    }

    fn begin(&mut self, stream: StreamKey) {
        self.rounds += 1;
        self.streams.insert(stream, self.rounds);
    }

    fn end(&mut self, stream: StreamKey) {
        self.streams.remove(&stream);
    }
}

type Wishes = watch::Receiver<Vec<StreamWish>>;

fn wish_for(wanted: &mut Wishes, stream: StreamKey) -> Option<StreamWish> {
    let wishes = wanted.borrow_and_update();
    wishes.iter().find(|wish| wish.stream == stream).copied()
}

/// Has every wanted stream followed by a task of its own.
pub(in crate::live) async fn keep_streams(shared: Arc<Shared>, model: ShellModel) {
    let mut wanted = shared.streams_wanted.subscribe();
    let mut stopped = shared.stopped();
    // Dropped with this task, and the streams with the sessions of the core.
    let mut tasks: JoinSet<()> = JoinSet::new();
    let mut followed: HashMap<Id, StreamKey> = HashMap::new();
    while !*stopped.borrow() {
        let wishes = wanted.borrow_and_update().clone();
        let is_wanted = |stream: &StreamKey| wishes.iter().any(|wish| wish.stream == *stream);
        // The engine watches so many and no more: the ones that go make room
        // for the ones that come.
        if followed.values().all(is_wanted) {
            for wish in &wishes {
                if !followed.values().any(|stream| *stream == wish.stream) {
                    let shared = Arc::clone(&shared);
                    let task = tasks.spawn(follow_stream(shared, model.clone(), wish.stream));
                    followed.insert(task.id(), wish.stream);
                }
            }
        }
        tokio::select! {
            _ = stopped.changed() => break,
            changed = wanted.changed() => {
                if changed.is_err() {
                    break;
                }
            }
            Some(ended) = tasks.join_next_with_id() => {
                let id = ended.map_or_else(|error| error.id(), |(id, ())| id);
                followed.remove(&id);
            }
        }
    }
}

/// Watches one stream for as long as it is wanted, and gives it back.
async fn follow_stream(shared: Arc<Shared>, model: ShellModel, stream: StreamKey) {
    let mut wanted = shared.streams_wanted.subscribe();
    while let Some(answer) = ask(&shared, stream, &mut wanted).await {
        let Err(error) = answer else {
            follow_pictures(&shared, stream, &mut wanted).await;
            break;
        };
        let opened = |wish: &StreamWish| wish.opened;
        if wish_for(&mut wanted, stream).as_ref().is_some_and(opened) {
            let outcome = Outcome::WatchRefused { stream, error };
            shared.background(&model, Input::Outcome(outcome));
            // Nothing is tried again in a loop: told, the window wants it no
            // longer.
            wait_until(stream, &mut wanted, |_| false).await;
            break;
        }
        // The camera in the corner of a screen simply has no picture, and
        // the screen the user opened stays. Should they open the camera, it
        // is asked for again.
        if !wait_until(stream, &mut wanted, opened).await {
            break;
        }
    }
    shared.streams_asked.send_modify(|asked| asked.end(stream));
    shared.unwatch(stream).await;
}

/// Asks the engine for `stream` and waits for the answer of the party, which
/// confirms a subscription. `None` when the stream is no longer wanted: that
/// is not kept waiting, and the engine is told to stop asking next.
async fn ask(
    shared: &Shared,
    stream: StreamKey,
    wanted: &mut Wishes,
) -> Option<Result<(), VideoError>> {
    shared
        .streams_asked
        .send_modify(|asked| asked.begin(stream));
    let watching = shared.watch(stream);
    tokio::pin!(watching);
    loop {
        wish_for(wanted, stream)?;
        tokio::select! {
            changed = wanted.changed() => changed.ok()?,
            answer = &mut watching => return Some(answer),
        }
    }
}

/// Keeps the pictures of a watched stream on only while somebody can see
/// them, until the stream is no longer wanted: off, the stream stays watched
/// and its sound goes on.
async fn follow_pictures(shared: &Shared, stream: StreamKey, wanted: &mut Wishes) {
    // The engine takes them from the moment a stream is asked for.
    let mut on = true;
    while let Some(wish) = wish_for(wanted, stream) {
        if wish.pictures != on {
            on = wish.pictures;
            if on {
                // They come back in a new slot.
                shared.set_pictures(stream, true).await;
                shared
                    .streams_asked
                    .send_modify(|asked| asked.begin(stream));
            } else {
                // No picture is read from here on: what the slot holds is
                // the last one from before, and the slot goes.
                shared.streams_asked.send_modify(|asked| asked.end(stream));
                shared.set_pictures(stream, false).await;
            }
        }
        if wanted.changed().await.is_err() {
            return;
        }
    }
}

/// Waits until the wish for `stream` is as `is_met` says; `false` when the
/// stream is no longer wanted.
async fn wait_until(
    stream: StreamKey,
    wanted: &mut Wishes,
    is_met: impl Fn(&StreamWish) -> bool,
) -> bool {
    while let Some(wish) = wish_for(wanted, stream) {
        if is_met(&wish) {
            return true;
        }
        if wanted.changed().await.is_err() {
            break;
        }
    }
    false
}

/// Hears from the canvas which of its cells have room for a camera, for
/// [`follow_camera_cells`].
pub(in crate::live) fn watch_camera_cells(shared: &Arc<Shared>, model: &ShellModel) -> Watch {
    let (shared, cells) = (Arc::clone(shared), model.camera_cells_signal());
    Watch::new(move || cells.with(|cells: &Vec<StreamName>| shared.cells_drawn(cells)))
}

/// Has a turn take which cells of the canvas the window drew large enough
/// for the camera in the corner of a screen, whenever that changed.
pub(in crate::live) async fn follow_camera_cells(shared: Arc<Shared>, model: ShellModel) {
    let mut cells = shared.camera_cells.subscribe();
    let mut stopped = shared.stopped();
    while !*stopped.borrow() {
        tokio::select! {
            _ = stopped.changed() => break,
            changed = cells.changed() => {
                if changed.is_err() {
                    break;
                }
                let cells = cells.borrow_and_update().clone();
                shared.background(&model, Input::CameraCells(cells));
            }
        }
    }
}
