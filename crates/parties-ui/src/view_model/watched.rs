//! The watched streams, and what of each is the toolkit's while a hand is on
//! it: the volume its slider holds, and where the small picture of a camera
//! is dragged. Every stream has these for itself, so two that are on the
//! canvas together share neither. Which presses change what is watched is said
//! in [`presses`], and what the pointer points at in [`pointer`].

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use lurq::core::{ElementRef, Signal};

use super::{ShellModel, set_if_changed};
use crate::model::{
    CanvasDrawn, CenterView, SelfState, ShellState, StreamName, StreamView, UserId, View,
    VoiceRoom, Watching, WholeScreen,
};

pub(crate) mod keyboard;
mod opened;
mod own_window;
mod own_windows;
mod page_press;
mod pointer;
mod presses;

pub(crate) use opened::Opened;
pub(crate) use own_window::OwnWindow;
pub(crate) use pointer::{Drawn, Stood};
pub(crate) use presses::InWindow;
pub use presses::{SAME_PLACE, SAME_PLACE_OF_A_FINGER, SECOND_PRESS, STAYS_OPEN};

pub(crate) fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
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

/// What a window of its own draws a stream from. It is one value: a window can
/// be drawn between any two that are written, and the rooms of one party with
/// the user of another have no room in them.
#[derive(Clone, PartialEq)]
struct RoomOfVoice {
    /// The voice room the watched streams are of, whichever party is in front.
    room: Option<VoiceRoom>,
    /// Who the user is in it.
    me: UserId,
}

impl RoomOfVoice {
    fn of(me: &SelfState, rooms: &[VoiceRoom], elsewhere: Option<&VoiceRoom>) -> Self {
        Self {
            room: me.room_of_voice(rooms, elsewhere).cloned(),
            me: me.voice_user,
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
    room: Signal<RoomOfVoice>,
    /// One for each watched stream, and none for others.
    held: Mutex<HashMap<StreamName, Held>>,
    /// What the window drew of its canvas: no part of the state.
    canvas_drawn: Signal<CanvasDrawn>,
    /// Where the tiles of the streams of the room are drawn.
    room_tiles: Mutex<HashMap<StreamName, ElementRef>>,
    /// The last press by a key, until the keyboard went where it leads.
    by_key: Mutex<Option<ByKey>>,
    keyboard: keyboard::Keyboard,
    presses: presses::Presses,
    page_press: page_press::PagePress,
    pointer: pointer::Pointer,
    by_tap: opened::ByTap,
    own_windows: own_windows::OwnWindows,
}

impl WatchedPlace {
    pub(super) fn new(state: &ShellState) -> Self {
        let elsewhere = state.voice_elsewhere.as_ref();
        let room = RoomOfVoice::of(&state.me, &state.voice_rooms, elsewhere);
        let held = state.watching.streams.iter();
        let held = held.map(|view| (view.name(), Held::new(view.volume)));
        Self {
            held: Mutex::new(held.collect()),
            watching: Signal::new(state.watching.clone()),
            room: Signal::new(room),
            canvas_drawn: Signal::new(CanvasDrawn::default()),
            room_tiles: Mutex::default(),
            by_key: Mutex::default(),
            keyboard: keyboard::Keyboard::new(),
            presses: presses::Presses::new(),
            page_press: page_press::PagePress::new(),
            pointer: pointer::Pointer::new(),
            by_tap: opened::ByTap::new(),
            own_windows: own_windows::OwnWindows::new(),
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

    /// The room of the user's voice where it is of another party than the one
    /// in front, in which the user is `me`. Else it is among the rooms of that.
    pub(super) fn elsewhere(&self, me: &Signal<SelfState>) -> Option<VoiceRoom> {
        if me.with_untracked(|me| me.room_here().is_some()) {
            return None;
        }
        self.room.with_untracked(|it| it.room.clone())
    }

    /// Takes the room the watched streams are of: one of the `rooms` of the
    /// party in front, or the one `elsewhere`.
    pub(super) fn take_room(
        &self,
        me: &SelfState,
        rooms: &[VoiceRoom],
        elsewhere: Option<VoiceRoom>,
    ) {
        let room = RoomOfVoice::of(me, rooms, elsewhere.as_ref());
        set_if_changed(&self.room, room);
    }

    /// Takes the watched streams. A volume that is in `base` as it is in
    /// `watching` was not changed by the owner of the state: its slider may
    /// have moved on since, and keeps what it holds.
    pub(super) fn take(&self, watching: Watching, base: Option<&Watching>) {
        self.own_windows.keep(&watching);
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

    /// The voice room the watched streams are of, whichever party is in front,
    /// and who the user is there ([`SelfState::room_of_voice`]).
    pub(crate) fn room_of_voice(&self) -> (Option<VoiceRoom>, UserId) {
        let RoomOfVoice { room, me } = self.inner.watched.room.get();
        (room, me)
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

    /// What the window draws alone, over all of itself: it is to fill the
    /// screen, and its room is what the middle of the window shows. A view
    /// that reads it is drawn again when any of that changes.
    ///
    /// A page has the screen for as long as the state says so: its room may be
    /// away for a while after a lost connection.
    pub fn full_screen(&self) -> Option<WholeScreen> {
        let signals = &self.inner.signals;
        if let Some(page) = self.page_on_screen() {
            return Some(WholeScreen::Page(page.number));
        }
        let stream = self.inner.watched.watching.with(|it| it.full_screen)?;
        let shown = !self.onboarding_shown()
            && matches!(signals.switcher.get().view, View::Party(_))
            && signals.party_settings.get().is_none()
            && signals.center.get() == CenterView::Room;
        shown.then_some(stream.into())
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

    /// How the canvas is drawn: which streams have a cell that is large enough for
    /// the camera in its corner, and whether a page and pictures have room beside
    /// each other. The canvas writes it when it is laid out, and the owner of the
    /// state asks for no picture beyond that.
    pub fn canvas_drawn_signal(&self) -> Signal<CanvasDrawn> {
        self.inner.watched.canvas_drawn.clone()
    }

    /// The canvas is drawn with one part of that changed.
    pub(crate) fn canvas_is_drawn(&self, change: impl FnOnce(&mut CanvasDrawn)) {
        let signal = &self.inner.watched.canvas_drawn;
        let mut drawn = signal.get_untracked();
        change(&mut drawn);
        set_if_changed(signal, drawn);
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
}
