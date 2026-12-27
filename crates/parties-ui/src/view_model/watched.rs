//! The watched streams, and what of each is the toolkit's while a hand is on
//! it: the volume its slider holds, and where the small picture of a camera
//! is dragged. Every stream has these for itself, so two that are on the
//! canvas together share neither. Which presses change what is watched is said
//! in [`presses`], and what the pointer points at in [`pointer`].

use std::{
    collections::HashMap,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use lurq::core::{ElementRef, Signal};

use super::{ShellModel, set_if_changed};
use crate::model::{CenterView, StreamName, StreamView, View, Watching};

mod opened;
mod pointer;
mod presses;

pub(crate) use opened::Opened;
pub(crate) use pointer::{Drawn, Stood};
pub use presses::{SAME_PLACE, SAME_PLACE_OF_A_FINGER, SECOND_PRESS, STAYS_OPEN};

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a slider and a drag write themselves, for one stream.
#[derive(Clone)]
struct Held {
    /// How loud its sound is, in percent.
    volume: Signal<i32>,
    /// The top left corner of the small picture in the stream's area while
    /// it is dragged; `None` while it rests in its corner.
    camera_drag: Signal<Option<(f32, f32)>>,
}

impl Held {
    fn new(volume: i32) -> Self {
        Self {
            volume: Signal::new(volume),
            camera_drag: Signal::new(None),
        }
    }
}

/// A key pressed a button that changes what is watched. That may take the
/// button away: the keyboard goes on where the stream is then.
struct ByKey {
    stream: StreamName,
    /// Whether the stream is watched once the press is answered.
    watched: bool,
}

/// The part of the view model that is about the watched streams.
pub(super) struct WatchedPlace {
    /// The streams; their volumes are stale here, the sliders own them.
    watching: Signal<Watching>,
    /// One for each watched stream, and none for others.
    held: Mutex<HashMap<StreamName, Held>>,
    /// The streams whose cells were laid out large enough for a camera. Not
    /// part of the state: it says what the window drew.
    camera_cells: Signal<Vec<StreamName>>,
    /// Where the canvas is drawn: the keyboard goes there when the strip
    /// under it has no place for it any more.
    canvas_area: ElementRef,
    /// Where the tiles of the streams of the room are drawn.
    room_tiles: Mutex<HashMap<StreamName, ElementRef>>,
    /// The last press by a key, until the keyboard went where it leads.
    by_key: Mutex<Option<ByKey>>,
    /// The keyboard was on the canvas when a stream took the whole screen.
    under_the_screen: AtomicBool,
    presses: presses::Presses,
    pointer: pointer::Pointer,
    by_tap: opened::ByTap,
}

impl WatchedPlace {
    pub(super) fn new(watching: Watching) -> Self {
        let held = watching.streams.iter();
        let held = held.map(|view| (view.name(), Held::new(view.volume)));
        Self {
            held: Mutex::new(held.collect()),
            watching: Signal::new(watching),
            camera_cells: Signal::new(Vec::new()),
            canvas_area: ElementRef::new(),
            room_tiles: Mutex::default(),
            by_key: Mutex::default(),
            under_the_screen: AtomicBool::new(false),
            presses: presses::Presses::default(),
            pointer: pointer::Pointer::new(),
            by_tap: opened::ByTap::new(),
        }
    }

    fn by_key(&self) -> MutexGuard<'_, Option<ByKey>> {
        lock(&self.by_key)
    }

    fn held(&self) -> MutexGuard<'_, HashMap<StreamName, Held>> {
        lock(&self.held)
    }

    /// What is held of a stream; for one that is not watched, something that
    /// nothing else has.
    fn held_of(&self, name: StreamName) -> Held {
        let held = self.held().get(&name).cloned();
        held.unwrap_or_else(|| Held::new(100))
    }

    /// The streams with the volumes the sliders hold.
    pub(super) fn now(&self) -> Watching {
        let mut watching = self.watching.get_untracked();
        for view in &mut watching.streams {
            view.volume = self.held_of(view.name()).volume.get_untracked();
        }
        watching
    }

    pub(super) fn full_screen_untracked(&self) -> bool {
        self.watching
            .with_untracked(|watching| watching.full_screen.is_some())
    }

    /// Takes the watched streams. A volume that is in `base` as it is in
    /// `watching` was not changed by the owner of the state: its slider may
    /// have moved on since, and keeps what it holds.
    pub(super) fn take(&self, watching: Watching, base: Option<&Watching>) {
        let streams: Vec<(Held, &StreamView)> = {
            let mut held = self.held();
            held.retain(|name, _| watching.get(*name).is_some());
            let streams = watching.streams.iter().map(|view| {
                let new = || Held::new(view.volume);
                let held = held.entry(view.name()).or_insert_with(new);
                (held.clone(), view)
            });
            streams.collect()
        };
        for (held, view) in streams {
            let before = base.and_then(|base| base.get(view.name()));
            if before.is_none_or(|before| before.volume != view.volume) {
                set_if_changed(&held.volume, view.volume);
            }
            // A drag ends with its picture: when the stream has none to
            // draw, where the drag had it is forgotten.
            let drawn = !view.popped_out && view.camera.is_some_and(|inset| !inset.hidden);
            if !drawn {
                set_if_changed(&held.camera_drag, None);
            }
        }
        set_if_changed(&self.watching, watching);
    }
}

/// The stream that has the place of `before[on]` in the order now that the
/// streams are `now`, else the last one: the keyboard goes there from one that
/// is no more.
pub(crate) fn in_its_place(
    before: &[StreamName],
    on: usize,
    now: &[StreamName],
) -> Option<StreamName> {
    let stay = before[..on].iter().filter(|name| now.contains(name));
    now.get(stay.count()).or(now.last()).copied()
}

impl ShellModel {
    /// The streams the user watches, with the volumes their sliders hold
    /// right now.
    pub fn watching(&self) -> Watching {
        let place = &self.inner.watched;
        let mut watching = place.watching.get();
        for view in &mut watching.streams {
            view.volume = place.held_of(view.name()).volume.get();
        }
        watching
    }

    /// A stream the user watches. Unlike [`Self::watching`] it follows the
    /// volume of no other.
    pub fn watched(&self, name: StreamName) -> Option<StreamView> {
        let place = &self.inner.watched;
        let view = place
            .watching
            .with(|watching| watching.get(name).cloned())?;
        let volume = place.held_of(name).volume.get();
        Some(StreamView { volume, ..view })
    }

    /// The streams the main window draws, in their order.
    pub fn canvas(&self) -> Vec<StreamName> {
        let on_canvas = |watching: &Watching| watching.on_canvas().map(StreamView::name).collect();
        self.inner.watched.watching.with(on_canvas)
    }

    /// The stream of a phone, which shows one at a time: the one its room
    /// draws, or that fills it. Everything that is a phone's asks here and
    /// nowhere else.
    ///
    /// There is never a second one behind it. A phone sends
    /// [`Command::WatchStream`](crate::commands::Command::WatchStream) alone,
    /// which takes the place of what is watched; it adds no stream, has no
    /// window for one, and its "back" is one of pages, not of the places of
    /// the window.
    pub fn stream_of_phone(&self) -> Option<StreamView> {
        let on_canvas = |watching: &Watching| watching.on_canvas().map(StreamView::name).next();
        let name = self.inner.watched.watching.with(on_canvas)?;
        self.watched(name)
    }

    /// The streams in windows of their own.
    pub fn popped_out(&self) -> Vec<StreamName> {
        let apart = |watching: &Watching| watching.apart().map(StreamView::name).collect();
        self.inner.watched.watching.with(apart)
    }

    /// The first of them, as the window of it asks when it is closed.
    pub(crate) fn popped_out_untracked(&self) -> Option<StreamName> {
        let first = |watching: &Watching| watching.apart().map(StreamView::name).next();
        self.inner.watched.watching.with_untracked(first)
    }

    /// The stream the window draws alone, over all of itself: it is to fill
    /// the screen, and its room is what the middle of the window shows. A
    /// view that reads it is drawn again when any of that changes.
    pub fn full_screen(&self) -> Option<StreamName> {
        let signals = &self.inner.signals;
        let stream = self.inner.watched.watching.with(|it| it.full_screen)?;
        let shown = !self.onboarding_shown()
            && matches!(signals.switcher.get().view, View::Party(_))
            && signals.party_settings.get().is_none()
            && signals.center.get() == CenterView::Room;
        shown.then_some(stream)
    }

    /// What is watched, for what has to act before any of it is drawn.
    pub(crate) fn watching_signal(&self) -> Signal<Watching> {
        self.inner.watched.watching.clone()
    }

    /// The volume of a watched stream in percent. The slider edits it in
    /// place.
    pub fn stream_volume_signal(&self, stream: StreamName) -> Signal<i32> {
        self.inner.watched.held_of(stream).volume
    }

    /// Where the camera's small picture on a stream is while it is dragged;
    /// the drag edits it in place, and writes `None` when it ends.
    pub fn camera_drag_signal(&self, stream: StreamName) -> Signal<Option<(f32, f32)>> {
        self.inner.watched.held_of(stream).camera_drag
    }

    /// Which streams have a cell on the canvas that is large enough for the
    /// camera in its corner. The canvas writes it when it is laid out, and
    /// the owner of the state asks for no camera beyond these.
    pub fn camera_cells_signal(&self) -> Signal<Vec<StreamName>> {
        self.inner.watched.camera_cells.clone()
    }

    /// Whether more than one stream is watched, on the canvas or in windows
    /// of their own.
    pub(crate) fn watches_several(&self) -> bool {
        let several = |watching: &Watching| watching.streams.len() > 1;
        self.inner.watched.watching.with(several)
    }

    /// The place of the tile of `stream` in the room, for the element that
    /// draws it.
    pub(crate) fn tile_in_room(&self, stream: StreamName) -> ElementRef {
        let mut tiles = lock(&self.inner.watched.room_tiles);
        tiles.entry(stream).or_default().clone()
    }

    /// The streams of the room are `streams` now: nothing is kept of others.
    pub(crate) fn keep_room_tiles(&self, streams: &[StreamName]) {
        let watched = &self.inner.watched;
        lock(&watched.room_tiles).retain(|stream, _| streams.contains(stream));
        let mut by_key = watched.by_key();
        by_key.take_if(|press| !streams.contains(&press.stream));
    }

    /// The tile of a stream in the room that is under a resting pointer.
    pub(crate) fn room_tile_under_pointer(&self) -> Option<Drawn> {
        let tiles = lock(&self.inner.watched.room_tiles);
        self.under_pointer(tiles.iter().map(|(stream, place)| (*stream, place)))
    }

    /// The stream whose button a key pressed, until the keyboard went where it
    /// leads.
    pub(crate) fn followed_by_the_keyboard(&self) -> Option<StreamName> {
        let by_key = self.inner.watched.by_key();
        by_key.as_ref().map(|press| press.stream)
    }

    /// The canvas, which a stream on the whole screen covers, had the keyboard
    /// before that, or `is` not the place it goes back to any more.
    pub(crate) fn keyboard_is_under_the_screen(&self, is: bool) {
        let place = &self.inner.watched.under_the_screen;
        place.store(is, Ordering::Relaxed);
    }

    /// The canvas went with the whole screen: whether the keyboard, which it
    /// had, goes to what has its place.
    pub(crate) fn goes_on_from_under_the_screen(&self) -> bool {
        let place = &self.inner.watched.under_the_screen;
        place.swap(false, Ordering::Relaxed) && self.pressed_by_key()
    }

    /// The tile the keyboard goes to, now that the tiles of the room are
    /// drawn again.
    pub(crate) fn takes_the_keyboard(&self) -> Option<ElementRef> {
        let left = {
            let mut by_key = self.inner.watched.by_key();
            by_key.take_if(|press| !press.watched)
        };
        left.map(|press| self.tile_in_room(press.stream))
    }

    /// The stream whose tile in the strip the keyboard goes to, once the
    /// strip is drawn with what a key made of `watched`.
    pub(crate) fn brings_the_keyboard(&self, watched: &[StreamName]) -> Option<StreamName> {
        let mut by_key = self.inner.watched.by_key();
        let answered = by_key.take_if(|it| watched.contains(&it.stream) == it.watched);
        answered.map(|press| press.stream)
    }

    /// The place of the canvas, for the element that draws it.
    pub(crate) fn canvas_area(&self) -> ElementRef {
        self.inner.watched.canvas_area.clone()
    }
}
