//! Which presses on a button that changes what is watched count.
//!
//! Such a press changes the buttons: another one may be under the pointer or
//! have the keyboard by then, also where the strip gives its place to the
//! tiles of the room or takes it from them. So there is one guard for the
//! strip, the tiles of the room, the way back and the one into a window of its
//! own in the bar of a stream, and the way out of that window on the canvas.
//! Every one of these buttons presses through it
//! ([`ShellModel::changes_watching`]), and the buttons that stand among them
//! drop what these would drop ([`ShellModel::command_if_meant`]):
//!
//! - What follows a press that counted, by the same pointer in the same place
//!   within [`SECOND_PRESS`], is its second half.
//! - What a pointer did not go to it does not press ([`super::pointer`]).
//! - A finger points at nothing before it presses. Its first tap on a tile or
//!   a picture whose buttons are away brings them ([`super::opened`]), and
//!   the next one presses.
//!
//! A key is one press until it is let go, however often the system repeats it.
//! The keyboard may be on any button by then, or in a field, so that is no
//! rule of these buttons: the window hears every key first, and drops one that
//! has pressed ([`ShellModel::has_pressed`]).
//!
//! The guard is one for all the windows of the client. A press may close the
//! window it was in, or open one where it was, and its second half then lands
//! in another: there any button may be under it, so that whole place takes no
//! press for as long ([`ShellModel::pressed_elsewhere`]). The windows of
//! streams press through [`super::own_window`]. The page of an activity, in which
//! any button of its plugin may be, is such a place too ([`super::page_press`]).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use lurq::{
    app::{
        ctx::{Ctx, Timeout},
        events::{KeyboardEvent, MouseEvent, PointerKind},
        window::WindowHandle,
    },
    core::Signal,
};

use super::{ByKey, lock};
use crate::{commands::Command, model::StreamName, view_model::ShellModel};

/// How long after a press its second half may come. An arrow of the strip
/// keeps its place for as long.
pub const SECOND_PRESS: Duration = Duration::from_millis(500);
/// How far from a press another one is in the same place: as far apart as
/// the two of a double click may be.
pub const SAME_PLACE: f32 = 4.0;
/// The same for a finger or a pen, whose two taps never land on one spot.
pub const SAME_PLACE_OF_A_FINGER: f32 = 40.0;
/// How long a tile or a picture stays open that a tap opened.
pub const STAYS_OPEN: Duration = Duration::from_secs(4);

/// Which window of the client something is pressed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum InWindow {
    Main,
    /// The one a stream has for itself.
    OfStream(StreamName),
}

/// A window, and where on the screen it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Standing {
    window: InWindow,
    /// Its top left corner, in physical pixels.
    corner: (f32, f32),
    /// How many of these a logical one has.
    scale: f32,
}

impl Standing {
    /// A window nobody said anything of yet.
    const fn unknown(window: InWindow) -> Self {
        Self {
            window,
            corner: (0.0, 0.0),
            scale: 1.0,
        }
    }

    fn of(window: InWindow, handle: &WindowHandle) -> Self {
        let info = handle.info();
        Self {
            window,
            corner: (info.x as f32, info.y as f32),
            scale: info.scale_factor.max(0.1),
        }
    }
}

/// A key, as the system reports it.
#[derive(Clone)]
struct Key {
    name: String,
    /// Its place on the keyboard, where the system says it.
    code: String,
    /// The window it went down in; `None` once that is gone.
    window: Option<InWindow>,
}

impl Key {
    fn of(event: &KeyboardEvent, window: InWindow) -> Self {
        Self {
            name: event.key.clone(),
            code: event.code.clone(),
            window: Some(window),
        }
    }

    /// With Shift let go before it, a key comes up under another name.
    fn is(&self, other: &Self) -> bool {
        self.name == other.name || (!self.code.is_empty() && self.code == other.code)
    }
}

/// A press of the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    kind: PointerKind,
    at: (f32, f32),
    standing: Standing,
}

impl Place {
    pub(super) const fn of(event: &MouseEvent, standing: Standing) -> Self {
        Self {
            kind: event.pointer_kind,
            at: (event.x, event.y),
            standing,
        }
    }

    /// Where it is in the window at `other`.
    fn seen_from(self, other: Standing) -> (f32, f32) {
        if self.standing.window == other.window {
            return self.at;
        }
        self.on_screen_from(other)
    }

    /// The same by where the two are on the screen, also where they are one window
    /// that moved.
    pub(super) fn on_screen_from(self, other: Standing) -> (f32, f32) {
        let own = self.standing;
        let seen = |at: f32, corner: f32, from: f32| (corner + at * own.scale - from) / other.scale;
        (
            seen(self.at.0, own.corner.0, other.corner.0),
            seen(self.at.1, own.corner.1, other.corner.1),
        )
    }

    /// Whether the pointer, which is at `other` by now, went away from this place on
    /// the screen. Where its window moved meanwhile, it was to a few pixels.
    pub(super) fn is_left_on_screen_by(self, other: Self) -> bool {
        if self.standing == other.standing {
            return self.is_left_by(other);
        }
        let at = self.on_screen_from(other.standing);
        let apart = (at.0 - other.at.0).hypot(at.1 - other.at.1);
        self.kind != other.kind || apart > SAME_PLACE_OF_A_FINGER
    }

    /// Whether `other` is of another pointer or in another place. The system
    /// says where a window is to a few pixels, with an edge nobody sees or
    /// without: two windows have the room of a finger for the same place.
    fn is_left_by(self, other: Self) -> bool {
        let one_window = self.standing.window == other.standing.window;
        let same = match self.kind {
            PointerKind::Mouse if one_window => SAME_PLACE,
            _ => SAME_PLACE_OF_A_FINGER,
        };
        let at = self.seen_from(other.standing);
        let apart = (at.0 - other.at.0).hypot(at.1 - other.at.1);
        self.kind != other.kind || apart > same
    }
}

/// What a press that counted makes of the canvas.
#[derive(Clone, Copy, Default)]
pub(super) struct Leads {
    /// Whether it leaves a stream there.
    has_canvas: bool,
    /// The stream it is about, and whether that is watched then.
    stream: Option<(StreamName, bool)>,
}

/// The last presses that counted, as long as something may follow them. That
/// of the pointer is [`Presses::pointer`].
#[derive(Default)]
struct Counted {
    /// The keys that pressed, until each is let go; none of them twice.
    keys: Vec<Key>,
    /// The key that went down last, until it presses or is let go.
    down: Option<Key>,
    leads: Leads,
    /// Whether the last of them is the keyboard's.
    by_key: bool,
}

/// The guard of the windows.
pub(super) struct Presses {
    counted: Arc<Mutex<Counted>>,
    /// The last press of the pointer that counted.
    pointer: Signal<Option<Place>>,
    /// Forgets that. The main window has the clock for it, which goes on while
    /// nothing of the window can be seen.
    ends: Mutex<Option<Timeout>>,
    /// Where the windows of the client are.
    standing: Mutex<HashMap<InWindow, Standing>>,
}

impl Presses {
    pub(super) fn new() -> Self {
        Self {
            counted: Arc::default(),
            pointer: Signal::new(None),
            ends: Mutex::default(),
            standing: Mutex::default(),
        }
    }

    pub(super) fn standing(&self, window: InWindow) -> Standing {
        let known = lock(&self.standing).get(&window).copied();
        known.unwrap_or(Standing::unknown(window))
    }

    /// `window` closes: where it was is nothing to anybody. It hears no key come
    /// up any more, and another window of its stream begins with none of its
    /// keys: they are dropped only where the system repeats them.
    pub(super) fn is_gone(&self, window: InWindow) {
        lock(&self.standing).remove(&window);
        let mut counted = lock(&self.counted);
        let Counted { keys, down, .. } = &mut *counted;
        for key in keys.iter_mut().chain(down) {
            key.window.take_if(|of| *of == window);
        }
    }

    /// `event` counts, a press in `window` that `leads` somewhere: it is what
    /// the next is held against. One that does not count changes nothing here.
    pub(super) fn counts(&self, event: &MouseEvent, window: InWindow, leads: Leads) {
        let by_a_key = {
            let mut counted = lock(&self.counted);
            (counted.leads, counted.by_key) = (leads, event.from_keyboard);
            // A tool may press as the keyboard does with no key down: nothing
            // would ever let that go.
            let key = counted.down.take_if(|_| event.from_keyboard);
            let by_a_key = key.is_some();
            counted.keys.extend(key);
            by_a_key
        };
        if !by_a_key {
            let place = Place::of(event, self.standing(window));
            self.pointer.set(Some(place));
        }
        if let Some(ends) = &*lock(&self.ends) {
            ends.restart();
        }
    }

    /// Whether `event`, in `window`, is the second half of a press that counted.
    pub(super) fn are_followed_by(&self, event: &MouseEvent, window: InWindow) -> bool {
        // Another key than those that pressed: the window drops these.
        let by_a_key = event.from_keyboard && lock(&self.counted).down.is_some();
        let now = Place::of(event, self.standing(window));
        let same_place = |press: Place| !press.is_left_by(now);
        !by_a_key && self.pointer.get_untracked().is_some_and(same_place)
    }

    /// The pointer is where `event` says in `window`: one that went elsewhere
    /// means what it presses next.
    pub(super) fn pointer_moved(&self, event: &MouseEvent, window: InWindow) {
        let now = Place::of(event, self.standing(window));
        let press = self.pointer.get_untracked();
        if press.is_some_and(|press| press.is_left_by(now)) {
            self.pointer.set(None);
        }
    }

    /// What the pointer itself pressed just now in the main window, where that
    /// was the last press that counted.
    fn just_pointed(&self) -> Option<Leads> {
        let pressed = self.pointer.get_untracked()?.standing.window;
        let counted = lock(&self.counted);
        (pressed == InWindow::Main && !counted.by_key).then_some(counted.leads)
    }

    /// A key went down in `window`, or is repeated by the system while it is
    /// held. Returns whether it has had its press since it did: it presses
    /// nothing else then, whatever has the keyboard by now.
    ///
    /// One that pressed in another window is that press only for as long as the
    /// system repeats it: this window may not have heard it come up.
    pub(super) fn has_pressed(&self, event: &KeyboardEvent, window: InWindow) -> bool {
        let mut counted = lock(&self.counted);
        let key = Key::of(event, window);
        let goes_on =
            |pressed: &Key| pressed.is(&key) && (pressed.window == key.window || event.repeat);
        let spent = counted.keys.iter().any(goes_on);
        if !spent {
            counted.keys.retain(|pressed| !pressed.is(&key));
            counted.down = Some(key);
        }
        spent
    }

    /// A key came up, in whichever window.
    pub(super) fn key_let_go(&self, event: &KeyboardEvent) {
        let mut counted = lock(&self.counted);
        let key = Key::of(event, InWindow::Main);
        counted.down.take_if(|down| down.is(&key));
        counted.keys.retain(|pressed| !pressed.is(&key));
    }

    /// `window` has the keyboard no more, and will not hear of a key that comes
    /// up.
    pub(super) fn let_go_of_keys(&self, window: InWindow) {
        let mut counted = lock(&self.counted);
        counted.down.take_if(|down| down.window == Some(window));
        counted
            .keys
            .retain(|pressed| pressed.window != Some(window));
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
        let stream = outcome(&command);
        move |event: MouseEvent| {
            if !model.is_meant(&event, false) {
                event.stop_propagation();
                return;
            }
            let has_canvas = match &command {
                Command::LeaveStream(name) | Command::PopOutStream(name) => {
                    model.canvas().iter().any(|other| other != name)
                }
                _ => true,
            };
            let watched = &model.inner.watched;
            let (presses, leads) = (&watched.presses, Leads { has_canvas, stream });
            presses.counts(&event, InWindow::Main, leads);
            model.close_opened(|_| true);
            let by_key = stream.filter(|_| event.from_keyboard);
            *watched.by_key() = by_key.map(|(stream, watched)| ByKey { stream, watched });
            model.command(command.clone())(event);
        }
    }

    /// The answer to a press of a button that stands among those and changes
    /// something else: [`Self::command`], unless it is one that would not count
    /// there.
    pub(crate) fn command_if_meant(
        &self,
        command: Command,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        self.guarded_command(command, false)
    }

    /// The same for a button that lies on a picture and not in its bar: that
    /// the buttons of the bar became others is nothing to it.
    pub(crate) fn command_beside_bar(
        &self,
        command: Command,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        self.guarded_command(command, true)
    }

    fn guarded_command(
        &self,
        command: Command,
        beside_bar: bool,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        let model = self.clone();
        move |event: MouseEvent| {
            if model.is_meant(&event, beside_bar) {
                let pointer = &model.inner.watched.pointer;
                pointer.pressed(!event.from_keyboard);
                model.command(command.clone())(event);
            } else {
                event.stop_propagation();
            }
        }
    }

    /// The answer to a double click on the picture of `stream`, which is the
    /// button "Full screen". What lies on the picture may wait for a move, and
    /// the picture be the one the pointer went to still.
    pub(crate) fn double_click_if_meant(
        &self,
        stream: StreamName,
        command: Command,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        let model = self.clone();
        move |event: MouseEvent| {
            let went_to = model.inner.watched.pointer.went_to(stream);
            if model.is_meant(&event, false) || went_to && !model.follows_a_press(&event) {
                model.pointer_goes_to(stream);
                model.command(command.clone())(event);
            }
        }
    }

    /// Whether `event` is a press of what the pointer went to, and no second
    /// half of another; `beside_bar` for one on a picture and not on its bar.
    fn is_meant(&self, event: &MouseEvent, beside_bar: bool) -> bool {
        // A finger that lifted rests nowhere.
        let points = !event.from_keyboard && event.pointer_kind != PointerKind::Touch;
        let waits = points && self.inner.watched.pointer.waits(beside_bar);
        !waits && !self.follows_a_press(event)
    }

    /// Whether the pointer pressed just now, and what it pressed leaves streams
    /// on the canvas or, without `has_canvas`, none.
    pub(crate) fn just_pointed(&self, has_canvas: bool) -> bool {
        let leads = self.inner.watched.presses.just_pointed();
        leads.is_some_and(|leads| leads.has_canvas == has_canvas)
    }

    /// Whether the pointer pressed just now what makes `stream` one that is
    /// `watched`, or not.
    pub(crate) fn just_pointed_at(&self, stream: StreamName, watched: bool) -> bool {
        let leads = self.inner.watched.presses.just_pointed();
        leads.is_some_and(|leads| leads.stream == Some((stream, watched)))
    }

    /// Whether `event` is the second half of a press that counted.
    pub(crate) fn follows_a_press(&self, event: &MouseEvent) -> bool {
        let presses = &self.inner.watched.presses;
        presses.are_followed_by(event, InWindow::Main)
    }

    /// Whether `event`, in the main window, is the second half of a press that
    /// was in the window of a stream.
    pub(crate) fn follows_a_press_elsewhere(&self, event: &MouseEvent) -> bool {
        let press = self.inner.watched.presses.pointer.get_untracked();
        let elsewhere = press.is_some_and(|press| press.standing.window != InWindow::Main);
        elsewhere && self.follows_a_press(event)
    }

    /// The pointer of the main window is where `event` says.
    pub(super) fn pointer_of_main_moved(&self, event: &MouseEvent) {
        let presses = &self.inner.watched.presses;
        presses.pointer_moved(event, InWindow::Main);
    }

    /// `window` is where `handle` says. A handle says where its window was when
    /// it was asked for, so whoever is drawn again as the window moves tells it.
    pub(crate) fn window_stands(&self, window: InWindow, handle: &WindowHandle) {
        let standing = Standing::of(window, handle);
        lock(&self.inner.watched.presses.standing).insert(window, standing);
    }

    /// Where the pointer just pressed something that counted in another window
    /// than `window`: a place in this one, for as long as a second press there
    /// may be the second half. Whoever draws what takes that press reads it.
    pub(crate) fn pressed_elsewhere(&self, window: InWindow) -> Option<(f32, f32)> {
        let presses = &self.inner.watched.presses;
        let press = presses.pointer.get();
        let press = press.filter(|press| press.standing.window != window)?;
        Some(press.seen_from(presses.standing(window)))
    }

    /// Gives the guard the clock of the main window.
    pub(crate) fn time_presses(&self, ctx: &mut Ctx) {
        let presses = &self.inner.watched.presses;
        let pointer = presses.pointer.clone();
        let ends = ctx.create_timeout(SECOND_PRESS, move || {
            if pointer.get_untracked().is_some() {
                pointer.set(None);
            }
        });
        *lock(&presses.ends) = Some(ends);
        self.time_page_press(ctx);
    }

    /// [`Presses::has_pressed`] in the main window.
    pub(crate) fn has_pressed(&self, event: &KeyboardEvent) -> bool {
        let presses = &self.inner.watched.presses;
        presses.has_pressed(event, InWindow::Main)
    }

    /// The key that made `event`, where one did, has had its press: it presses
    /// nothing else until it is let go.
    pub(crate) fn spend_key(&self, event: &MouseEvent) {
        let mut counted = lock(&self.inner.watched.presses.counted);
        if let Some(key) = counted.down.take_if(|_| event.from_keyboard) {
            counted.keys.push(key);
        }
    }

    /// A key came up.
    pub(crate) fn key_let_go(&self, event: &KeyboardEvent) {
        self.inner.watched.presses.key_let_go(event);
    }

    /// [`Presses::let_go_of_keys`] of the main window.
    pub(crate) fn let_go_of_keys(&self) {
        self.inner.watched.presses.let_go_of_keys(InWindow::Main);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{StreamSource, UserId};

    #[test]
    fn a_finger_and_a_pen_have_more_room_for_the_same_place_than_a_mouse() {
        let press = |kind, x| Place {
            kind,
            at: (x, 0.0),
            standing: Standing::unknown(InWindow::Main),
        };
        let left = |kind, x| press(kind, 0.0).is_left_by(press(kind, x));
        assert!(!left(PointerKind::Mouse, SAME_PLACE));
        assert!(left(PointerKind::Mouse, SAME_PLACE + 0.1));
        for kind in [PointerKind::Touch, PointerKind::Pen] {
            assert!(!left(kind, SAME_PLACE_OF_A_FINGER));
            assert!(left(kind, SAME_PLACE_OF_A_FINGER + 0.1));
        }
        assert!(press(PointerKind::Mouse, 0.0).is_left_by(press(PointerKind::Touch, 0.0)));
    }

    #[test]
    fn two_windows_have_the_same_place_where_they_are_on_the_screen() {
        let press = |window, corner, scale, at| Place {
            kind: PointerKind::Mouse,
            at,
            standing: Standing {
                window,
                corner,
                scale,
            },
        };
        let stream = InWindow::OfStream((UserId(1), StreamSource::Screen));
        // The window of a stream over the main one, on a screen of 150 %.
        let own = press(stream, (-900.0, 300.0), 1.5, (400.0, 20.0));
        let main = |at| press(InWindow::Main, (-1500.0, 30.0), 1.5, at);
        assert_eq!(own.seen_from(main((0.0, 0.0)).standing), (800.0, 200.0));
        assert!(!own.is_left_by(main((800.0, 200.0))));
        // A few pixels are what the system does not say.
        assert!(!own.is_left_by(main((808.0, 192.0))));
        assert!(own.is_left_by(main((400.0, 20.0))));
        // In its own window it is where it is, wherever that went.
        let moved = press(stream, (5000.0, 0.0), 1.0, (400.0, 20.0));
        assert!(!own.is_left_by(moved));
    }
}
