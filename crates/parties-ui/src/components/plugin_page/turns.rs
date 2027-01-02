//! Whose page the window's thread draws next, and when.
//!
//! A page can change as often as it likes, and what one change costs the
//! window is not to be told from what differs: so it is measured, all that the
//! window did for it included, and then all pages of the client together are
//! left alone for [`REST`] times as long. However many there are, they have a
//! third of the thread's time, as long as no turn is longer than [`LONGEST`].
//! What moves in their scenes has the window draw in between, and that counts as
//! well ([`PageTurns::frame_ends`]).
//! What keeps turns that short is how a page is drawn: many nodes that changed
//! as one ([`MAX_BY_THEMSELVES`](super::shown::MAX_BY_THEMSELVES)), and members
//! without a component of their own ([`faces`](super::faces)). The numbers are
//! in `docs/architecture/21-plugins.md`, section 5.7.
//!
//! Whoever has something to draw stands in a line, once, and goes to its end
//! after its turn. So a page that always has something waits for each of the
//! others in between. A window that is not seen draws nothing: whoever does
//! not come for its turn within [`PATIENCE`] is passed over by the next, and
//! stands behind when it comes after all.

use std::{
    collections::VecDeque,
    sync::{Arc, LazyLock, Mutex, Weak},
    time::{Duration, Instant},
};

use super::{
    board::{Board, locked},
    faces::Faces,
    flights::air::Air,
};

/// How many times as long as a turn took nobody has one after it.
const REST: u32 = 2;
/// More than this no turn counts: the first picture of a window or a computer
/// that slept meanwhile takes longer, and holds the pages up for a second at
/// most. None of the pages that were measured takes as long, whatever they
/// changed; one that did would have more than its part of the time.
const LONGEST: Duration = Duration::from_millis(500);
/// How long the first of the line has to begin its turn.
const PATIENCE: Duration = Duration::from_millis(100);

/// What tells the time. A test has one of its own.
type WindowTime = Arc<dyn Fn() -> Instant + Send + Sync>;

/// The turns of the pages that share the thread of a window, and the room they
/// have together for the pictures of members and for what moves in scenes. Every copy is the same.
#[derive(Clone)]
pub struct PageTurns(Arc<Turns>);

struct Turns {
    time: WindowTime,
    line: Mutex<Line>,
    faces: Faces,
    air: Air,
}

struct Line {
    free_at: Instant,
    /// When the last turn was over.
    ended: Instant,
    /// A picture of the window in which something moves is being drawn since then.
    frame: Option<Instant>,
    taken: Option<Taken>,
    waiting: VecDeque<Waiting>,
}

/// Something is being drawn.
struct Taken {
    by: Weak<Board>,
    since: Instant,
}

struct Waiting {
    board: Weak<Board>,
    since: Instant,
}

impl PageTurns {
    /// A line that goes by this time.
    pub fn by(time: impl Fn() -> Instant + Send + Sync + 'static) -> Self {
        let now = time();
        let line = Line {
            free_at: now,
            ended: now,
            frame: None,
            taken: None,
            waiting: VecDeque::new(),
        };
        Self(Arc::new(Turns {
            time: Arc::new(time),
            line: Mutex::new(line),
            faces: Faces::default(),
            air: Air::default(),
        }))
    }

    /// The one of all pages of the client.
    pub(super) fn of_the_client() -> Self {
        static ALL: LazyLock<PageTurns> = LazyLock::new(|| PageTurns::by(Instant::now));
        ALL.clone()
    }

    pub(super) fn faces(&self) -> &Faces {
        &self.0.faces
    }

    pub(super) fn air(&self) -> &Air {
        &self.0.air
    }

    pub(super) fn now(&self) -> Instant {
        (self.0.time)()
    }

    /// `board` has something to draw. It answers with the time after which it
    /// is to ask again, and with none when it is its turn.
    pub(super) fn ask(&self, board: &Arc<Board>) -> Duration {
        let now = self.now();
        locked(&self.0.line).wait_of(board, now)
    }

    /// Begins the turn of `board`, if it has one now.
    pub(super) fn take(&self, board: &Arc<Board>) -> bool {
        let now = self.now();
        let mut line = locked(&self.0.line);
        if !line.wait_of(board, now).is_zero() {
            return false;
        }
        line.waiting.pop_front();
        line.taken = Some(Taken {
            by: Arc::downgrade(board),
            since: now,
        });
        true
    }

    /// All that the turn of `board` made the window do is done. If it had one,
    /// this answers with whoever is to ask now, for being next.
    pub(super) fn end(&self, board: &Arc<Board>) -> Option<Arc<Board>> {
        let now = self.now();
        let mut line = locked(&self.0.line);
        let taken = line.taken.take_if(|taken| is(&taken.by, board))?;
        let took = now.saturating_duration_since(taken.since);
        line.free_at = now + REST * took.min(LONGEST);
        line.ended = now;
        line.frame = None;
        line.next()
    }

    /// The window begins to draw a picture in which something of a page moves. Every
    /// page of which something does says so, and the first counts.
    pub(super) fn frame_begins(&self) {
        let now = self.now();
        locked(&self.0.line).frame.get_or_insert(now);
    }

    /// It is done. Unless it was the turn of a page, which has its own count, the
    /// next turn is later for it: but never much, or something that moves for long
    /// would hold up every page there is.
    pub(super) fn frame_ends(&self) {
        let now = self.now();
        let mut line = locked(&self.0.line);
        let Some(since) = line.frame.take().filter(|_| line.taken.is_none()) else {
            return;
        };
        let took = now.saturating_duration_since(since).min(LONGEST);
        let later = line.free_at + (REST + 1) * took;
        line.free_at = later.min(line.ended + LONGEST).max(line.free_at);
    }

    /// `board` has nothing to draw any more. If it stood in the line, this
    /// answers as [`Self::end`] does.
    pub(super) fn leave(&self, board: &Arc<Board>) -> Option<Arc<Board>> {
        let mut line = locked(&self.0.line);
        let had = line.waiting.len();
        line.waiting.retain(|waiting| !is(&waiting.board, board));
        if line.waiting.len() == had {
            return None;
        }
        line.next()
    }
}

impl Line {
    fn next(&self) -> Option<Arc<Board>> {
        self.waiting.iter().find_map(|next| next.board.upgrade())
    }

    fn wait_of(&mut self, board: &Arc<Board>, now: Instant) -> Duration {
        let is_there = |board: &Weak<Board>| board.strong_count() > 0;
        self.waiting.retain(|waiting| is_there(&waiting.board));
        self.taken.take_if(|taken| !is_there(&taken.by));
        let mut waiting = self.waiting.iter();
        let place = waiting.position(|waiting| is(&waiting.board, board));
        let place = place.unwrap_or_else(|| {
            self.waiting.push_back(Waiting {
                board: Arc::downgrade(board),
                since: now,
            });
            self.waiting.len() - 1
        });
        let patience = |places: usize| PATIENCE * u32::try_from(places).unwrap_or(u32::MAX);
        if self.taken.is_some() {
            return patience(place + 1);
        }
        let begins = self.free_at.max(self.waiting[0].since) + patience(place);
        let wait = begins.saturating_duration_since(now);
        if wait.is_zero() {
            // None of those before it came.
            self.waiting.drain(..place);
        }
        wait
    }
}

fn is(one: &Weak<Board>, board: &Arc<Board>) -> bool {
    std::ptr::eq(one.as_ptr(), Arc::as_ptr(board))
}
