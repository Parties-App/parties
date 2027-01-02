//! Where the window has been, and the way back there.
//!
//! What the window shows is state that a [`Command`] changes, and so is
//! this: whoever owns the state notes each [`Place`] the window comes to
//! ([`History::arrive`]), and [`Command::GoBack`] and
//! [`Command::GoForward`] walk along them ([`History::step`]). The way to a
//! place is made of the commands a person would send to get there
//! ([`Place::way`]), so going back does to a draft, to a stream or to a
//! role that is being changed what a press on the switcher or on a channel
//! does, and never more: no command that joins or leaves a room, leaves a
//! party or starts a share is among them. Going back is no press for a stream
//! all the same: what was opened last of a page and the streams stays that.
//!
//! What lies over a place (a menu, a card, a dialog) is no place: going
//! back closes that first (`ShellModel::go`).
//!
//! The streams that are watched in the middle of the window are one place,
//! the canvas ([`CanvasPlace`]). A stream that is added to it, leaves it or
//! ends changes that place and makes no other; "Watch", which puts another
//! canvas in its stead, does, and going back brings the streams back that it
//! replaced, without those that ended. The page of an activity on the canvas is no
//! part of the place: going back or forward leaves it where it is.

use std::collections::VecDeque;

use super::{
    CenterView, ChannelId, PartyId, PartySettingsPage, RoomId, SettingsPage, ShellState,
    StreamName, View, Watching, watching::MAX_WATCHED,
};
use crate::commands::Command;

/// How many places are kept behind the one the window is on, and as many
/// before it. The one that was left longest ago is forgotten for a new one.
pub const MAX_PLACES: usize = 50;

/// Something the window can be on, and be brought back to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Home,
    Settings(SettingsPage),
    Party(PartyId, PartyPlace),
}

/// What of a party the window is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartyPlace {
    /// The chat of a text channel.
    Chat(ChannelId),
    /// The tiles of the voice room the user is in. A stream that is in a
    /// window of its own leaves the tiles where they are.
    Room(RoomId),
    /// Streams of that room, watched in its place.
    Canvas(CanvasPlace),
    /// A page of the settings of the party.
    Settings(PartySettingsPage),
}

/// The streams on the canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasPlace {
    /// Which canvas it is ([`Watching::canvas`]).
    canvas: u64,
    /// In their order, with nothing between two of them.
    streams: [Option<StreamName>; MAX_WATCHED],
}

impl CanvasPlace {
    /// The canvas of `watching`; `None` while no stream is on it.
    pub fn of(watching: &Watching) -> Option<Self> {
        let names = watching.on_canvas().map(|view| view.name());
        Self::new(watching.canvas, names)
    }

    /// The canvas `canvas` with these streams; `None` without any.
    pub fn new(canvas: u64, names: impl Iterator<Item = StreamName>) -> Option<Self> {
        let mut streams = [None; MAX_WATCHED];
        for (place, name) in streams.iter_mut().zip(names) {
            *place = Some(name);
        }
        streams[0].is_some().then_some(Self { canvas, streams })
    }

    fn streams(&self) -> impl Iterator<Item = StreamName> {
        self.streams.iter().copied().flatten()
    }

    /// What there still is of it: the canvas as it is `now` when it is the
    /// same one, or else the streams of it that are still shared, as many as
    /// there is room for. The ones in windows of their own, `apart`, are
    /// among the most that are watched, and stay in their windows.
    ///
    /// What the way back brings is exactly this, so that the window is then
    /// on the place the history says it is on.
    pub fn left(
        &self,
        now: Option<Self>,
        apart: &[StreamName],
        is_shared: impl Fn(StreamName) -> bool,
    ) -> Option<Self> {
        let comes = |name: &StreamName| !apart.contains(name) && is_shared(*name);
        let room = MAX_WATCHED.saturating_sub(apart.len());
        now.filter(|now| now.canvas == self.canvas)
            .or_else(|| Self::new(self.canvas, self.streams().filter(comes).take(room)))
    }

    pub fn has_streams_of(&self, other: &Self) -> bool {
        self.streams == other.streams
    }

    /// Whether the window has not left it: the canvas is the same one, or
    /// has the same streams.
    fn is_still(&self, other: &Self) -> bool {
        self.canvas == other.canvas || self.has_streams_of(other)
    }

    /// The commands that bring it back in a room whose canvas has the
    /// streams `now`.
    fn way(&self, now: Option<Self>) -> Vec<Command> {
        let mut names = self.streams();
        let Some(first) = names.next() else {
            return Vec::new();
        };
        if now.is_some_and(|now| now.has_streams_of(self)) {
            // They are watched, and only the room has to come into view.
            return room_as_it_is().into();
        }
        let watch = Command::WatchStream(first.0, first.1);
        core::iter::once(watch)
            .chain(names.map(Command::AddStream))
            .collect()
    }
}

/// What brings the room into view with all that is on it. Pressed while it is on show
/// its channel leads to the tiles.
const fn room_as_it_is() -> [Command; 2] {
    [Command::ShowChat, Command::ShowRoom]
}

impl Place {
    /// The place `state` shows. The first run is none: it is gone through
    /// once, and nothing leads back into it.
    pub fn of(state: &ShellState) -> Option<Self> {
        if state.onboarding.is_some() {
            return None;
        }
        let party = match state.switcher.view {
            View::Home => return Some(Self::Home),
            View::Settings => return Some(Self::Settings(state.settings_page)),
            View::Party(party) => party,
        };
        let canvas = CanvasPlace::of(&state.watching);
        let part = match (&state.party_settings, state.center, &state.me.room) {
            (Some(page), ..) => PartyPlace::Settings(*page),
            (None, CenterView::Room, Some(room)) => {
                canvas.map_or(PartyPlace::Room(room.id), PartyPlace::Canvas)
            }
            _ => PartyPlace::Chat(state.selected_channel),
        };
        Some(Self::Party(party, part))
    }

    /// The commands that bring the window here from anywhere. `selected` is
    /// the channel its party has open now: that one is only shown, since a
    /// press on it means its newest messages. `canvas` is what the user
    /// watches now, wherever the window is.
    pub fn way(self, selected: Option<ChannelId>, canvas: Option<CanvasPlace>) -> Vec<Command> {
        let (party, part) = match self {
            Self::Home => return vec![Command::CloseMenus, Command::ShowView(View::Home)],
            Self::Settings(page) => {
                return vec![
                    Command::CloseMenus,
                    Command::ShowSettingsPage(page),
                    Command::ShowView(View::Settings),
                ];
            }
            Self::Party(party, part) => (party, part),
        };
        let mut way = vec![Command::CloseMenus, Command::ShowView(View::Party(party))];
        if let PartyPlace::Settings(page) = part {
            way.push(Command::ShowPartySettings(page));
            return way;
        }
        way.push(Command::ClosePartySettings);
        match part {
            PartyPlace::Chat(channel) if selected == Some(channel) => way.push(Command::ShowChat),
            PartyPlace::Chat(channel) => way.push(Command::SelectChannel(channel)),
            // Each stream goes by itself: the page of an activity, which is no
            // place, stays.
            PartyPlace::Room(_) => {
                let streams = canvas.iter().flat_map(CanvasPlace::streams);
                way.extend(room_as_it_is());
                way.extend(streams.map(Command::LeaveStream));
            }
            PartyPlace::Canvas(place) => way.extend(place.way(canvas)),
            PartyPlace::Settings(_) => {}
        }
        way
    }

    /// Whether this is a canvas, and another one than there is `now`. Who
    /// goes to it begins a canvas of its own number, also where a stream of
    /// it is on the canvas already: "Watch" makes none for one that is alone
    /// there, and the canvas that is left would count as the one come to.
    pub fn is_another_canvas(&self, now: Option<CanvasPlace>) -> bool {
        match self {
            Self::Party(_, PartyPlace::Canvas(place)) => {
                now.is_none_or(|now| now.canvas != place.canvas)
            }
            _ => false,
        }
    }

    /// Whether the window has not left this place for `other`.
    fn is_still(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Party(party, PartyPlace::Canvas(canvas)),
                Self::Party(other_party, PartyPlace::Canvas(other)),
            ) => party == other_party && canvas.is_still(other),
            _ => self == other,
        }
    }
}

/// Which way along the places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Back,
    Forward,
}

impl Direction {
    /// The command that goes this way.
    pub const fn command(self) -> Command {
        match self {
            Self::Back => Command::GoBack,
            Self::Forward => Command::GoForward,
        }
    }
}

/// The place the window is on, and the ones to either side of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    /// The newest last. At most [`MAX_PLACES`].
    back: VecDeque<Place>,
    here: Option<Place>,
    /// The nearest last. At most [`MAX_PLACES`]: they come from `back`.
    forward: Vec<Place>,
}

impl History {
    /// The window is on `place` now, whatever brought it there. Where it is
    /// already, nothing changes.
    ///
    /// A place that `is_there` denies was not left but went: the channel
    /// was deleted, the room was left, the stream is over. What the window
    /// shows instead takes its turn, and the way forward stays.
    pub fn arrive(&mut self, place: Place, is_there: impl Fn(Place) -> bool) {
        let Some(left) = self
            .here
            .replace(place)
            .filter(|left| !left.is_still(&place))
        else {
            return;
        };
        if is_there(left) {
            self.forward.clear();
            push_bounded(&mut self.back, left);
        } else {
            // It may be where the window was before what went.
            self.back.pop_back_if(|before| before.is_still(&place));
        }
    }

    /// The place the window is recorded to be on.
    #[cfg(test)]
    pub fn here(&self) -> Option<Place> {
        self.here
    }

    /// Goes one place in `direction` and says where to: to what `left_of`
    /// leaves of it, since some of the streams of a canvas may have ended.
    /// Places of which nothing is left are passed and forgotten. `None`, and
    /// nothing has moved, where no place is left that way.
    pub fn step(
        &mut self,
        direction: Direction,
        left_of: impl Fn(Place) -> Option<Place>,
    ) -> Option<Place> {
        let next = loop {
            let next = match direction {
                Direction::Back => self.back.pop_back(),
                Direction::Forward => self.forward.pop(),
            }?;
            // The places between two of the same may be gone, and what is
            // left of a canvas may be what the window shows.
            let elsewhere = |next: &Place| self.here.is_none_or(|here| !here.is_still(next));
            if let Some(next) = left_of(next).filter(elsewhere) {
                break next;
            }
        };
        let left = self.here.replace(next);
        if let Some(left) = left.filter(|left| left_of(*left).is_some()) {
            match direction {
                Direction::Back => self.forward.push(left),
                Direction::Forward => push_bounded(&mut self.back, left),
            }
        }
        Some(next)
    }
}

/// Adds `place`, and forgets the oldest where there would be too many.
fn push_bounded(places: &mut VecDeque<Place>, place: Place) {
    if places.len() == MAX_PLACES {
        places.pop_front();
    }
    places.push_back(place);
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn page(page: SettingsPage) -> Place {
        Place::Settings(page)
    }

    const fn chat(channel: u64) -> Place {
        Place::Party(PartyId(1), PartyPlace::Chat(ChannelId(channel)))
    }

    fn been(places: &[Place]) -> History {
        let mut history = History::default();
        for place in places {
            history.arrive(*place, |_| true);
        }
        history
    }

    fn walk(history: &mut History, direction: Direction) -> Vec<Place> {
        std::iter::from_fn(|| history.step(direction, Some)).collect()
    }

    #[test]
    fn back_and_forward_go_along_the_places_and_stop_at_the_ends() {
        let places = [Place::Home, chat(3), page(SettingsPage::Keys), chat(4)];
        let mut history = been(&places);
        assert_eq!(walk(&mut history, Direction::Forward), []);
        assert_eq!(
            walk(&mut history, Direction::Back),
            [places[2], places[1], places[0]]
        );
        assert_eq!(walk(&mut history, Direction::Forward), places[1..]);
    }

    #[test]
    fn coming_to_where_one_is_adds_nothing_and_keeps_the_way_forward() {
        let mut history = been(&[Place::Home, Place::Home, chat(3), chat(3)]);
        assert_eq!(history, been(&[Place::Home, chat(3)]));
        assert_eq!(history.step(Direction::Back, Some), Some(Place::Home));
        history.arrive(Place::Home, |_| true);
        assert_eq!(history.step(Direction::Forward, Some), Some(chat(3)));
    }

    #[test]
    fn a_new_place_after_going_back_drops_the_way_forward() {
        let mut history = been(&[Place::Home, chat(3), chat(4)]);
        history.step(Direction::Back, Some);
        history.arrive(chat(5), |_| true);
        assert_eq!(history.step(Direction::Forward, Some), None);
        assert_eq!(walk(&mut history, Direction::Back), [chat(3), Place::Home]);
    }

    #[test]
    fn a_place_that_went_is_passed_and_what_came_instead_is_no_new_place() {
        let is_there = |place: Place| place != chat(4);
        let left = |place: Place| Some(place).filter(|place| is_there(*place));
        let mut history = been(&[Place::Home, chat(3), chat(4), chat(3), chat(5)]);
        // Between the two visits of one channel there is nothing any more.
        assert_eq!(history.step(Direction::Back, left), Some(chat(3)));
        assert_eq!(history.step(Direction::Back, left), Some(Place::Home));

        // The channel the window is on goes, and the window falls back on
        // the one before it.
        let mut history = been(&[Place::Home, chat(3), chat(4), chat(5)]);
        history.step(Direction::Back, Some);
        history.arrive(chat(3), is_there);
        assert_eq!(history.step(Direction::Back, left), Some(Place::Home));
        assert_eq!(history.step(Direction::Forward, left), Some(chat(3)));
        assert_eq!(history.step(Direction::Forward, left), Some(chat(5)));
    }

    #[test]
    fn no_more_places_are_kept_than_the_bound() {
        let places: Vec<Place> = (0..200).map(chat).collect();
        let mut history = been(&places);
        let back = walk(&mut history, Direction::Back);
        assert_eq!(back.len(), MAX_PLACES);
        assert_eq!(back.last(), Some(&chat(199 - MAX_PLACES as u64)));
        assert_eq!(walk(&mut history, Direction::Forward).len(), MAX_PLACES);
    }
}
