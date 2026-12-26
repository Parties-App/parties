//! Which presses on a button that changes what is watched count.
//!
//! Such a press changes the buttons: another one may be under the pointer or
//! have the keyboard by then, also where the strip gives its place to the
//! tiles of the room or takes it from them. So there is one guard for the
//! strip, the tiles of the room and, in the bar of a stream, the way back and
//! the one into a window of its own. Every one of these buttons presses
//! through it ([`ShellModel::changes_watching`]):
//!
//! - What follows a press that counted, by the same pointer in the same place
//!   within [`SECOND_PRESS`], is its second half. A key is one press until it
//!   is let go, however often the system repeats it.
//! - What moves under a pointer that rests is nothing it pointed at
//!   ([`Resting`]).
//! - A finger points at nothing before it presses. Its first tap on a tile
//!   whose buttons are away opens the tile, and the next one presses.

use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use lurq::{
    app::{
        ctx::{Ctx, Timeout},
        events::{KeyboardEvent, MouseEvent, PointerKind},
    },
    core::{ElementRef, Signal},
};

use super::ByKey;
use crate::{
    commands::Command,
    model::{RoomStream, StreamName, StreamSource},
    view_model::{ShellModel, set_if_changed},
};

/// How long after a press its second half may come. An arrow of the strip
/// keeps its place for as long.
pub const SECOND_PRESS: Duration = Duration::from_millis(500);
/// How far from a press another one is in the same place: as far apart as
/// the two of a double click may be.
pub const SAME_PLACE: f32 = 4.0;
/// The same for a finger, whose two taps never land on one spot.
pub const SAME_PLACE_OF_A_FINGER: f32 = 40.0;
/// How long a tile stays open that a tap opened.
pub const STAYS_OPEN: Duration = Duration::from_secs(4);

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the pointer rests while what is under it moves. The toolkit says
/// that it entered what comes there, and that is no reason to show or to do
/// anything: nobody pointed at it.
#[derive(Default)]
pub(crate) struct Resting {
    waits: AtomicBool,
    /// Where the pointer last was. The toolkit reports a move also when
    /// nothing but what is under the pointer changed.
    last: Mutex<Option<(f32, f32)>>,
}

impl Resting {
    pub(crate) fn wait_for_a_move(&self) {
        self.waits.store(true, Ordering::Release);
    }

    pub(crate) fn waits(&self) -> bool {
        self.waits.load(Ordering::Acquire)
    }

    /// The pointer is reported at `place`; returns whether it is one that
    /// moves.
    pub(crate) fn moved_to(&self, place: (f32, f32)) -> bool {
        if lock(&self.last).replace(place) != Some(place) {
            self.waits.store(false, Ordering::Release);
        }
        !self.waits()
    }
}

/// A key, as the system reports it.
#[derive(Clone)]
struct Key {
    name: String,
    /// Its place on the keyboard, where the system says it.
    code: String,
}

impl Key {
    fn of(event: &KeyboardEvent) -> Self {
        Self {
            name: event.key.clone(),
            code: event.code.clone(),
        }
    }

    /// With Shift let go before it, a key comes up under another name.
    fn is(&self, other: &Self) -> bool {
        self.name == other.name || (!self.code.is_empty() && self.code == other.code)
    }
}

/// A press of the pointer.
#[derive(Clone, Copy)]
struct Place {
    kind: PointerKind,
    at: (f32, f32),
}

impl Place {
    const fn of(event: &MouseEvent) -> Self {
        Self {
            kind: event.pointer_kind,
            at: (event.x, event.y),
        }
    }

    /// Whether `other` is of another pointer or in another place.
    fn is_left_by(self, other: Self) -> bool {
        let same = if self.kind == PointerKind::Touch {
            SAME_PLACE_OF_A_FINGER
        } else {
            SAME_PLACE
        };
        let apart = (self.at.0 - other.at.0).hypot(self.at.1 - other.at.1);
        self.kind != other.kind || apart > same
    }
}

/// The last presses that counted, as long as something may follow them.
#[derive(Default)]
struct Counted {
    pointer: Option<Place>,
    /// The key that pressed, until it is let go.
    key: Option<Key>,
    /// The key that went down last, until it is let go.
    down: Option<Key>,
    /// Whether the last of them leaves a stream on the canvas.
    has_canvas: bool,
    /// Whether the last of them is the keyboard's.
    by_key: bool,
}

impl Counted {
    fn is_followed_by(&self, event: &MouseEvent) -> bool {
        event.from_keyboard && self.key.is_some()
            || self
                .pointer
                .is_some_and(|press| !press.is_left_by(Place::of(event)))
    }

    fn count(&mut self, event: &MouseEvent, has_canvas: bool) {
        (self.has_canvas, self.by_key) = (has_canvas, event.from_keyboard);
        // A tool may press as the keyboard does with no key down: nothing
        // would ever let that go.
        match self.down.clone().filter(|_| event.from_keyboard) {
            Some(key) => self.key = Some(key),
            None => self.pointer = Some(Place::of(event)),
        }
    }
}

/// The guard of a window, and what of its tiles stands open.
pub(super) struct Presses {
    counted: Arc<Mutex<Counted>>,
    /// Forgets the press of the pointer. The window has the clock for it.
    ends: Mutex<Option<Timeout>>,
    resting: Resting,
    /// The pointer hovers: a mouse does, and a finger that comes to press does
    /// not.
    hovers: AtomicBool,
    /// Where a pen last was, while it is there.
    pen: Mutex<Option<(f32, f32)>>,
    /// The streams whose tiles the room shows; `None` before the first time.
    in_room: Mutex<Option<Vec<StreamName>>>,
    /// The tile of the strip that a tap opened.
    opened: Signal<Option<StreamName>>,
    /// Where it is.
    opened_place: Mutex<ElementRef>,
}

impl Presses {
    pub(super) fn new() -> Self {
        Self {
            counted: Arc::default(),
            ends: Mutex::default(),
            resting: Resting::default(),
            hovers: AtomicBool::new(false),
            pen: Mutex::default(),
            in_room: Mutex::default(),
            opened: Signal::new(None),
            opened_place: Mutex::default(),
        }
    }

    /// Whether `event` counts, a press after which the canvas has streams or,
    /// without `has_canvas`, none. One that counts is what the next is held
    /// against, and one that does not changes nothing.
    fn takes(&self, event: &MouseEvent, has_canvas: bool) -> bool {
        // A finger that lifted rests nowhere.
        let points = !event.from_keyboard && event.pointer_kind != PointerKind::Touch;
        if points && self.resting.waits() || lock(&self.counted).is_followed_by(event) {
            return false;
        }
        lock(&self.counted).count(event, has_canvas);
        if let Some(ends) = &*lock(&self.ends) {
            ends.restart();
        }
        set_if_changed(&self.opened, None);
        true
    }

    fn just_pressed(&self, has_canvas: bool) -> bool {
        let counted = lock(&self.counted);
        counted.has_canvas == has_canvas && (counted.pointer.is_some() || counted.key.is_some())
    }

    /// Whether the pointer itself made that press.
    fn just_pointed(&self, has_canvas: bool) -> bool {
        let counted = lock(&self.counted);
        counted.has_canvas == has_canvas && counted.pointer.is_some() && !counted.by_key
    }
}

/// The stream `command` is about, and whether it is watched after it.
const fn outcome(command: &Command) -> Option<(StreamName, bool)> {
    match command {
        Command::WatchStream(owner, source) => Some(((*owner, *source), true)),
        Command::AddStream(name) | Command::ReturnStream(name) => Some((*name, true)),
        Command::LeaveStream(name) => Some((*name, false)),
        _ => None,
    }
}

impl ShellModel {
    /// The answer to a press of a button that changes what is watched:
    /// [`Self::command`] for every press that counts, and nothing for the
    /// others.
    pub(crate) fn changes_watching(
        &self,
        command: Command,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        let model = self.clone();
        let outcome = outcome(&command);
        move |event: MouseEvent| {
            let watched = &model.inner.watched;
            let has_canvas = match &command {
                Command::LeaveStream(name) | Command::PopOutStream(name) => {
                    model.canvas().iter().any(|other| other != name)
                }
                _ => true,
            };
            if !watched.presses.takes(&event, has_canvas) {
                event.stop_propagation();
                return;
            }
            let by_key = outcome.filter(|_| event.from_keyboard);
            *watched.by_key() = by_key.map(|(stream, watched)| ByKey::new(stream, watched));
            model.command(command.clone())(event);
        }
    }

    /// Whether a press that counted was made just now, or its key is held, and
    /// it is one that leaves streams on the canvas or, without `has_canvas`,
    /// none.
    pub(crate) fn just_pressed(&self, has_canvas: bool) -> bool {
        self.inner.watched.presses.just_pressed(has_canvas)
    }

    /// Whether `event` is the second half of a press that counted.
    pub(crate) fn follows_a_press(&self, event: &MouseEvent) -> bool {
        lock(&self.inner.watched.presses.counted).is_followed_by(event)
    }

    /// Gives the guard the clock of the window.
    pub(crate) fn time_presses(&self, ctx: &mut Ctx) {
        let presses = &self.inner.watched.presses;
        let counted = Arc::clone(&presses.counted);
        let ends = ctx.create_timeout(SECOND_PRESS, move || lock(&counted).pointer = None);
        *lock(&presses.ends) = Some(ends);
    }

    /// A key went `down`, once more where it is held, or came up.
    pub(crate) fn follow_held_key(&self, event: &KeyboardEvent, down: bool) {
        let mut counted = lock(&self.inner.watched.presses.counted);
        let key = Key::of(event);
        if down {
            counted.down = Some(key);
        } else {
            counted.down.take_if(|held| held.is(&key));
            counted.key.take_if(|held| held.is(&key));
        }
    }

    /// The window has the keyboard no more, and will not hear of a key that
    /// comes up.
    pub(crate) fn let_go_of_keys(&self) {
        let mut counted = lock(&self.inner.watched.presses.counted);
        (counted.down, counted.key) = (None, None);
    }

    /// The pointer is reported at the place of `event`; returns whether it
    /// points at what is there ([`Self::points`]). One that went elsewhere
    /// means what it presses next.
    pub(crate) fn pointer_moved(&self, event: &MouseEvent) -> bool {
        let presses = &self.inner.watched.presses;
        let now = Place::of(event);
        let hovers = match now.kind {
            PointerKind::Mouse => true,
            // One that comes to tap says so with a move too, and only with one.
            PointerKind::Pen => {
                let came = lock(&presses.pen).replace(now.at);
                came.is_some_and(|at| at != now.at || presses.hovers.load(Ordering::Relaxed))
            }
            PointerKind::Touch => false,
        };
        presses.hovers.store(hovers, Ordering::Relaxed);
        let mut counted = lock(&presses.counted);
        counted.pointer.take_if(|press| press.is_left_by(now));
        presses.resting.moved_to(now.at);
        self.points()
    }

    /// The pointer left the window, or the finger and the pen the screen.
    pub(crate) fn pointer_left(&self) {
        let presses = &self.inner.watched.presses;
        *lock(&presses.pen) = None;
        presses.hovers.store(false, Ordering::Relaxed);
    }

    /// Whether the pointer hovers and what is under it is what it moved to.
    pub(crate) fn points(&self) -> bool {
        let hovers = &self.inner.watched.presses.hovers;
        hovers.load(Ordering::Relaxed) && !self.waits_for_a_move()
    }

    pub(crate) fn waits_for_a_move(&self) -> bool {
        self.inner.watched.presses.resting.waits()
    }

    /// What is under the pointer moved by itself: it is nothing to press
    /// until the pointer moves.
    pub(crate) fn wait_for_a_move(&self) {
        self.inner.watched.presses.resting.wait_for_a_move();
    }

    /// The room shows the tiles of `streams`, or none while it shows what is
    /// `watched`. What a press of the pointer brought is guarded by that press.
    /// Tiles, a strip and a canvas that come under it by themselves or with a
    /// key wait for it to move.
    pub(crate) fn room_shows(&self, watched: bool, streams: &[RoomStream]) {
        let shown = streams.iter().filter(|_| !watched);
        let shown = shown.filter(|stream| stream.source != StreamSource::Music);
        let shown: Vec<StreamName> = shown.map(|it| (it.owner, it.source)).collect();
        let presses = &self.inner.watched.presses;
        let Some(before) = lock(&presses.in_room).replace(shown.clone()) else {
            return;
        };
        let turned = before.is_empty() != shown.is_empty();
        let by_the_pointer = turned && presses.just_pointed(watched);
        if before != shown && !by_the_pointer {
            presses.resting.wait_for_a_move();
        }
    }

    /// The tile of the strip that a tap opened, for as long as it is open.
    pub(crate) fn opened_tile(&self) -> Option<StreamName> {
        self.inner.watched.presses.opened.get()
    }

    /// Opens the tile of `stream`, which is at `place`, and closes another.
    pub(crate) fn open_tile(&self, stream: StreamName, place: &ElementRef) {
        let presses = &self.inner.watched.presses;
        lock(&presses.opened_place).clone_from(place);
        set_if_changed(&presses.opened, Some(stream));
    }

    /// Closes the tile that is open, where `goes` says so of its stream.
    pub(crate) fn close_tile(&self, goes: impl FnOnce(StreamName) -> bool) {
        let opened = &self.inner.watched.presses.opened;
        if opened.get_untracked().is_some_and(goes) {
            opened.set(None);
        }
    }

    /// A press anywhere in the window: one beside the tile that is open
    /// closes it.
    pub(crate) fn pressed_beside_tile(&self, event: &MouseEvent) {
        let place = lock(&self.inner.watched.presses.opened_place).clone();
        let bounds = place.bounds();
        let on_it = place.is_attached()
            && (bounds.x..bounds.x + bounds.width).contains(&event.x)
            && (bounds.y..bounds.y + bounds.height).contains(&event.y);
        self.close_tile(|_| !on_it);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finger_has_more_room_for_the_same_place_than_a_mouse() {
        let press = |kind, x| Place { kind, at: (x, 0.0) };
        let left = |kind, x| press(kind, 0.0).is_left_by(press(kind, x));
        assert!(!left(PointerKind::Mouse, SAME_PLACE));
        assert!(left(PointerKind::Mouse, SAME_PLACE + 0.1));
        assert!(!left(PointerKind::Touch, SAME_PLACE_OF_A_FINGER));
        assert!(left(PointerKind::Touch, SAME_PLACE_OF_A_FINGER + 0.1));
        assert!(press(PointerKind::Mouse, 0.0).is_left_by(press(PointerKind::Touch, 0.0)));
    }

    #[test]
    fn a_pointer_that_waits_counts_again_once_it_is_in_another_place() {
        let resting = Resting::default();
        assert!(resting.moved_to((1.0, 1.0)));
        resting.wait_for_a_move();
        assert!(!resting.moved_to((1.0, 1.0)));
        assert!(resting.moved_to((1.0, 1.5)));
    }
}
