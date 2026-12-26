//! What is asked of the engine as the wishes change, against an engine that
//! writes down each call and answers when the test lets it.

use std::collections::{BTreeSet, HashSet};
use std::sync::Mutex;

use tokio::sync::Semaphore;
use tokio::task::JoinHandle;

use super::super::super::limits::MAX_SHOWN_STREAMS;
use super::super::super::source::SessionKey;
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    Watch(u32),
    Unwatch(u32),
    Pictures(u32, bool),
    Refused(u32),
}
use Call::{Pictures, Refused, Unwatch, Watch as Ask};

#[derive(Default)]
struct Noted {
    calls: Vec<Call>,
    /// The tracks the engine watches: from the call on, until the call that
    /// gives one back is done.
    watched: BTreeSet<u32>,
    /// The most of them there were at once.
    most: usize,
}

/// An engine of the test.
struct Noting {
    noted: Mutex<Noted>,
    /// The tracks it refuses.
    refuses: HashSet<u32>,
    /// A permit for each answer to a "watch", and for each that is given
    /// back: without one the call waits.
    confirms: Semaphore,
    gives_back: Semaphore,
}

impl Noting {
    fn note(&self, call: Call) {
        self.noted.lock().unwrap().calls.push(call);
    }
}

impl Calls for Noting {
    async fn watch(&self, stream: StreamKey) -> Result<(), VideoError> {
        self.note(Ask(stream.track));
        {
            let mut noted = self.noted.lock().unwrap();
            noted.watched.insert(stream.track);
            noted.most = noted.most.max(noted.watched.len());
        }
        self.confirms.acquire().await.unwrap().forget();
        if self.refuses.contains(&stream.track) {
            return Err(VideoError::NotInRoom);
        }
        Ok(())
    }

    async fn unwatch(&self, stream: StreamKey) {
        self.note(Unwatch(stream.track));
        self.gives_back.acquire().await.unwrap().forget();
        self.noted.lock().unwrap().watched.remove(&stream.track);
    }

    async fn set_pictures(&self, stream: StreamKey, on: bool) {
        self.note(Pictures(stream.track, on));
    }

    fn refused(&self, stream: StreamKey, _: VideoError) {
        self.note(Refused(stream.track));
    }
}

/// The driver on an engine of the test.
struct Driven {
    wishes: watch::Sender<Vec<StreamWish>>,
    asked: watch::Sender<AskedStreams>,
    engine: Arc<Noting>,
    /// Kept: without it the core has stopped.
    _stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

/// An engine that answers at once, but for `refuses`.
const AT_ONCE: usize = 1000;

impl Driven {
    fn on(refuses: &[u32], confirms: usize, gives_back: usize) -> Self {
        let wishes = watch::Sender::new(Vec::new());
        let stop = watch::Sender::new(false);
        let engine = Arc::new(Noting {
            noted: Mutex::default(),
            refuses: refuses.iter().copied().collect(),
            confirms: Semaphore::new(confirms),
            gives_back: Semaphore::new(gives_back),
        });
        let asked = watch::Sender::new(AskedStreams::default());
        let followers = Followers {
            wanted: wishes.subscribe(),
            asked: asked.clone(),
            calls: Arc::clone(&engine),
        };
        let task = tokio::spawn(followers.keep(stop.subscribe()));
        Self {
            wishes,
            asked,
            engine,
            _stop: stop,
            task,
        }
    }

    /// Publishes the wishes, as a turn does. The driver has not looked yet.
    fn wish(&self, wishes: impl IntoIterator<Item = StreamWish>) {
        self.wishes.send_replace(wishes.into_iter().collect());
    }

    /// What was called since the last time, once nothing goes on any more.
    /// All of it runs on the one thread of the test, which gives way more
    /// often than there are steps to make.
    async fn calls(&self) -> Vec<Call> {
        for _ in 0..500 {
            tokio::task::yield_now().await;
        }
        assert!(!self.task.is_finished(), "the driver goes on");
        core::mem::take(&mut self.engine.noted.lock().unwrap().calls)
    }

    /// Which time of asking for the pictures of a stream it is; `None`
    /// while none of them is drawn.
    fn round(&self, track: u32) -> Option<u64> {
        self.asked.borrow().round(opened(track).stream)
    }

    fn watched(&self) -> Vec<u32> {
        let noted = self.engine.noted.lock().unwrap();
        noted.watched.iter().copied().collect()
    }
}

/// The wish for a stream the user opened.
const fn opened(track: u32) -> StreamWish {
    StreamWish {
        stream: StreamKey {
            session: SessionKey(1),
            track,
        },
        pictures: true,
        opened: true,
    }
}

/// The wish for a camera that came along in the corner of a screen.
const fn corner(track: u32) -> StreamWish {
    StreamWish {
        opened: false,
        ..opened(track)
    }
}

#[tokio::test]
async fn a_stream_is_asked_for_once_and_given_back_once() {
    let driven = Driven::on(&[], AT_ONCE, AT_ONCE);
    assert_eq!(driven.calls().await, []);
    for _ in 0..3 {
        driven.wish([opened(5)]);
        assert_eq!(driven.calls().await, [Ask(5)]);
        // What else changes is not asked for as a stream again.
        driven.wish([opened(5)]);
        assert_eq!(driven.calls().await, []);
        let unseen = StreamWish {
            pictures: false,
            ..opened(5)
        };
        driven.wish([unseen]);
        assert_eq!(driven.calls().await, [Pictures(5, false)]);
        driven.wish([opened(5), opened(6)]);
        let mut calls = driven.calls().await;
        calls.sort_by_key(|call| *call != Ask(6));
        assert_eq!(calls, [Ask(6), Pictures(5, true)]);
        // One goes, and the other is left alone.
        driven.wish([opened(5)]);
        assert_eq!(driven.calls().await, [Unwatch(6)]);
        driven.wish([]);
        assert_eq!(driven.calls().await, [Unwatch(5)]);
    }
}

/// The last picture from before a pause is never drawn as the first one
/// after it: none is read while the pictures are off, and the ones that come
/// back are of another round.
#[tokio::test]
async fn pictures_are_read_only_while_they_are_asked_for_and_each_time_anew() {
    let driven = Driven::on(&[], AT_ONCE, 0);
    let unseen = StreamWish {
        pictures: false,
        ..opened(5)
    };
    let mut rounds = Vec::new();
    driven.wish([opened(5), opened(6)]);
    driven.calls().await;
    let other = driven.round(6);
    assert!(other.is_some());
    rounds.extend(driven.round(5));
    for _ in 0..3 {
        driven.wish([unseen, opened(6)]);
        driven.calls().await;
        assert_eq!(driven.round(5), None, "the pictures are off");
        driven.wish([opened(5), opened(6)]);
        driven.calls().await;
        rounds.extend(driven.round(5));
    }
    // From the moment it goes, not only once it was given back.
    driven.wish([opened(6)]);
    assert_eq!(driven.calls().await, [Unwatch(5)]);
    assert_eq!(driven.round(5), None, "the stream goes");
    driven.engine.gives_back.add_permits(1);
    driven.calls().await;
    assert_eq!(driven.round(5), None, "the stream is given back");
    driven.wish([opened(5), opened(6)]);
    driven.calls().await;
    rounds.extend(driven.round(5));
    assert_eq!(rounds.len(), 5);
    assert!(rounds.is_sorted_by(|one, next| one < next), "{rounds:?}");
    assert_eq!(driven.round(6), other, "the other one is left alone");
}

#[tokio::test]
async fn a_stream_that_goes_before_the_party_confirmed_is_given_back_once() {
    let driven = Driven::on(&[], 0, AT_ONCE);
    driven.wish([opened(5)]);
    assert_eq!(driven.calls().await, [Ask(5)]);
    driven.wish([]);
    assert_eq!(driven.calls().await, [Unwatch(5)]);
    driven.engine.confirms.add_permits(AT_ONCE);
    assert_eq!(driven.calls().await, []);
}

#[tokio::test]
async fn a_wish_that_left_and_came_back_before_the_driver_looked_costs_nothing() {
    let driven = Driven::on(&[], AT_ONCE, AT_ONCE);
    let both = [opened(5), opened(6)];
    driven.wish(both);
    assert_eq!(driven.calls().await, [Ask(5), Ask(6)]);
    // Many times over: still nothing, and no queue of wishes anywhere.
    for _ in 0..100 {
        driven.wish([]);
        driven.wish([opened(6)]);
        driven.wish(both);
    }
    assert_eq!(driven.calls().await, []);
    // Only the last of them counts.
    for _ in 0..100 {
        driven.wish(both);
        driven.wish([opened(6)]);
    }
    assert_eq!(driven.calls().await, [Unwatch(5)]);
}

#[tokio::test]
async fn a_wish_that_comes_back_while_the_stream_is_given_back_asks_again_after_it() {
    let driven = Driven::on(&[], AT_ONCE, 0);
    driven.wish([opened(5)]);
    driven.calls().await;
    driven.wish([]);
    assert_eq!(driven.calls().await, [Unwatch(5)]);
    driven.wish([opened(5)]);
    assert_eq!(driven.calls().await, [], "the two calls do not overtake");
    driven.engine.gives_back.add_permits(1);
    assert_eq!(driven.calls().await, [Ask(5)]);
    assert_eq!(driven.watched(), [5]);
}

#[tokio::test]
async fn streams_that_go_are_given_back_before_the_ones_that_come_are_asked_for() {
    let all = MAX_SHOWN_STREAMS as u32;
    let asks = |tracks: core::ops::Range<u32>| tracks.map(Ask).collect::<Vec<_>>();
    // Every stream replaced, and only some of them.
    for stay in [0, all / 2, all - 1] {
        let driven = Driven::on(&[], AT_ONCE, 0);
        driven.wish((0..all).map(opened));
        assert_eq!(driven.calls().await, asks(0..all));

        let come = all..2 * all - stay;
        driven.wish((0..stay).chain(come.clone()).map(opened));
        let mut gone = driven.calls().await;
        gone.sort_by_key(|call| match call {
            Unwatch(track) => *track,
            _ => u32::MAX,
        });
        assert_eq!(gone, (stay..all).map(Unwatch).collect::<Vec<_>>());
        // All but one were given back: the engine is as full as it can be
        // asked to be, and the last is waited for.
        let going = (all - stay) as usize;
        driven.engine.gives_back.add_permits(going - 1);
        assert_eq!(driven.calls().await, []);
        driven.engine.gives_back.add_permits(1);
        assert_eq!(driven.calls().await, asks(come.clone()));
        let now: Vec<u32> = (0..stay).chain(come).collect();
        assert_eq!(driven.watched(), now);
        let most = driven.engine.noted.lock().unwrap().most;
        assert_eq!(most, MAX_SHOWN_STREAMS, "never more than the engine takes");
    }
}

#[tokio::test]
async fn a_camera_that_was_refused_is_asked_for_again_when_the_user_opens_it() {
    let driven = Driven::on(&[8], AT_ONCE, AT_ONCE);
    driven.wish([opened(5), corner(8)]);
    // Nobody is told of the one that came along by itself, and it is not
    // tried again while nothing about it changes.
    assert_eq!(driven.calls().await, [Ask(5), Ask(8)]);
    driven.wish([opened(5), opened(6), corner(8)]);
    assert_eq!(driven.calls().await, [Ask(6)]);
    driven.wish([opened(5), opened(8)]);
    let mut calls = driven.calls().await;
    calls.retain(|call| *call != Unwatch(6));
    assert_eq!(calls, [Ask(8), Refused(8)]);
    // Told once, and never tried in a loop.
    driven.wish([opened(5), opened(6), opened(8)]);
    assert_eq!(driven.calls().await, [Ask(6)]);
    driven.wish([opened(5), opened(6)]);
    assert_eq!(driven.calls().await, [Unwatch(8)]);
}
