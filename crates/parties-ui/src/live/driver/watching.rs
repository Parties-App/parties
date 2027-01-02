//! Keeps the streams the user watches watched in the engine, and no other
//! ([`keep_streams`]): always the latest wish
//! ([`stream_wishes`](super::super::route::stream_wishes)).
//!
//! Each stream has a task of its own ([`Followers::follow`]), which asks for it,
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
use super::{Input, Shared, wishes::want};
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

/// What following the wishes calls. The tests have an engine of their own
/// behind it.
trait Calls: Send + Sync + 'static {
    /// Starts to watch a stream, and waits for the party to confirm.
    fn watch(&self, stream: StreamKey) -> impl Future<Output = Result<(), VideoError>> + Send;
    /// Gives a stream back.
    fn unwatch(&self, stream: StreamKey) -> impl Future<Output = ()> + Send;
    /// Turns the pictures of a watched stream on or off.
    fn set_pictures(&self, stream: StreamKey, on: bool) -> impl Future<Output = ()> + Send;
    /// A stream the user opened cannot be watched.
    fn refused(&self, stream: StreamKey, error: VideoError);
}

/// The engine, and the window that is told of a refusal.
struct Engine {
    shared: Arc<Shared>,
    model: ShellModel,
}

impl Calls for Engine {
    async fn watch(&self, stream: StreamKey) -> Result<(), VideoError> {
        self.shared.watch(stream).await
    }

    async fn unwatch(&self, stream: StreamKey) {
        self.shared.unwatch(stream).await;
    }

    async fn set_pictures(&self, stream: StreamKey, on: bool) {
        self.shared.set_pictures(stream, on).await;
    }

    fn refused(&self, stream: StreamKey, error: VideoError) {
        let outcome = Outcome::WatchRefused { stream, error };
        self.shared.background(&self.model, Input::Outcome(outcome));
    }
}

/// Has every wanted stream followed by a task of its own.
pub(in crate::live) async fn keep_streams(shared: Arc<Shared>, model: ShellModel) {
    let followers = Followers {
        wanted: shared.streams_wanted.subscribe(),
        asked: shared.streams_asked.clone(),
        calls: Arc::new(Engine {
            shared: Arc::clone(&shared),
            model,
        }),
    };
    followers.keep(shared.stopped()).await;
}

/// What the task of a stream works with: the wishes, what is asked for, and
/// whom it asks.
struct Followers<C> {
    wanted: Wishes,
    asked: watch::Sender<AskedStreams>,
    calls: Arc<C>,
}

impl<C> Clone for Followers<C> {
    fn clone(&self) -> Self {
        Self {
            wanted: self.wanted.clone(),
            asked: self.asked.clone(),
            calls: Arc::clone(&self.calls),
        }
    }
}

impl<C: Calls> Followers<C> {
    /// Follows every wanted stream until the core has stopped.
    async fn keep(mut self, mut stopped: watch::Receiver<bool>) {
        // Dropped with this task, and the streams with the sessions of the
        // core.
        let mut tasks: JoinSet<()> = JoinSet::new();
        let mut followed: HashMap<Id, StreamKey> = HashMap::new();
        while !*stopped.borrow() {
            let wishes = self.wanted.borrow_and_update().clone();
            let is_wanted = |stream: &StreamKey| wishes.iter().any(|wish| wish.stream == *stream);
            // The engine watches so many and no more: the ones that go make
            // room for the ones that come.
            if followed.values().all(is_wanted) {
                for wish in &wishes {
                    if !followed.values().any(|stream| *stream == wish.stream) {
                        let task = tasks.spawn(self.clone().follow(wish.stream));
                        followed.insert(task.id(), wish.stream);
                    }
                }
            }
            tokio::select! {
                _ = stopped.changed() => break,
                changed = self.wanted.changed() => {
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
    async fn follow(mut self, stream: StreamKey) {
        while let Some(answer) = self.ask(stream).await {
            let Err(error) = answer else {
                self.follow_pictures(stream).await;
                break;
            };
            let opened = |wish: &StreamWish| wish.opened;
            if wish_for(&mut self.wanted, stream).is_some_and(|wish| opened(&wish)) {
                self.calls.refused(stream, error);
                // Nothing is tried again in a loop: told, the window wants
                // it no longer.
                wait_until(stream, &mut self.wanted, |_| false).await;
                break;
            }
            // The camera in the corner of a screen simply has no picture,
            // and the screen the user opened stays. Should they open the
            // camera, it is asked for again.
            if !wait_until(stream, &mut self.wanted, opened).await {
                break;
            }
        }
        self.asked.send_modify(|asked| asked.end(stream));
        self.calls.unwatch(stream).await;
    }

    /// Asks for `stream` and waits for the answer of the party, which
    /// confirms a subscription. `None` when the stream is no longer wanted:
    /// that is not kept waiting, and the engine is told to stop asking next.
    async fn ask(&mut self, stream: StreamKey) -> Option<Result<(), VideoError>> {
        self.asked.send_modify(|asked| asked.begin(stream));
        let watching = self.calls.watch(stream);
        tokio::pin!(watching);
        loop {
            wish_for(&mut self.wanted, stream)?;
            tokio::select! {
                changed = self.wanted.changed() => changed.ok()?,
                answer = &mut watching => return Some(answer),
            }
        }
    }

    /// Keeps the pictures of a watched stream on only while somebody can see
    /// them, until the stream is no longer wanted: off, the stream stays
    /// watched and its sound goes on.
    async fn follow_pictures(&mut self, stream: StreamKey) {
        // The engine takes them from the moment a stream is asked for.
        let mut on = true;
        while let Some(wish) = wish_for(&mut self.wanted, stream) {
            if wish.pictures != on {
                on = wish.pictures;
                if on {
                    // They come back in a new slot.
                    self.calls.set_pictures(stream, true).await;
                    self.asked.send_modify(|asked| asked.begin(stream));
                } else {
                    // No picture is read from here on: what the slot holds
                    // is the last one from before, and the slot goes.
                    self.asked.send_modify(|asked| asked.end(stream));
                    self.calls.set_pictures(stream, false).await;
                }
            }
            if self.wanted.changed().await.is_err() {
                return;
            }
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

/// Hears from the canvas how it is drawn, for [`follow_canvas`]. It is said on the
/// thread that draws, so this only wakes that task.
pub(super) fn watch_canvas(shared: &Arc<Shared>, model: &ShellModel) -> Watch {
    let (shared, drawn) = (Arc::clone(shared), model.canvas_drawn_signal());
    Watch::new(move || want(&shared.canvas_drawn, drawn.get()))
}

/// Has a turn take how the window drew its canvas, whenever that changed: which
/// cells are large enough for the camera in the corner of a screen, and whether a
/// page and pictures have room beside each other.
pub(in crate::live) async fn follow_canvas(shared: Arc<Shared>, model: ShellModel) {
    let mut drawn = shared.canvas_drawn.subscribe();
    let mut stopped = shared.stopped();
    while !*stopped.borrow() {
        tokio::select! {
            _ = stopped.changed() => break,
            changed = drawn.changed() => {
                if changed.is_err() {
                    break;
                }
                let drawn = drawn.borrow_and_update().clone();
                shared.background(&model, Input::CanvasDrawn(drawn));
            }
        }
    }
}

#[cfg(test)]
mod tests;
