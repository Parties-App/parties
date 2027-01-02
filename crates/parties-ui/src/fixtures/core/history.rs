//! Going back and forward: the fixture's side of `model::history`.

use super::{FixtureCore, activities, streams};
use crate::{
    commands::Command,
    model::{CanvasPlace, Direction, PartyPlace, Place, ShellState, StreamName, StreamView},
};

impl FixtureCore {
    /// Applies `command` to `state`, and notes where the window is after
    /// it.
    pub fn handle(&mut self, state: &mut ShellState, command: Command) {
        // The place the window opened on, or one it was given from outside.
        self.note(state);
        match command {
            Command::GoBack => self.travel(state, Direction::Back),
            Command::GoForward => self.travel(state, Direction::Forward),
            other => self.apply(state, other),
        }
        if !streams::is_room_in_view(state) {
            activities::leave_screen(state);
        }
        self.note(state);
    }

    fn note(&mut self, state: &ShellState) {
        if let Some(place) = Place::of(state) {
            self.history.arrive(place, |place| is_there(state, place));
        }
    }

    fn travel(&mut self, state: &mut ShellState, direction: Direction) {
        // Nothing leads out of the first run but its own steps.
        if state.onboarding.is_some() {
            return;
        }
        if state.activities.page_on_screen().is_some() {
            return activities::leave_screen(state);
        }
        let next = self.history.step(direction, |place| left_of(state, place));
        let Some(place) = next else {
            return;
        };
        let canvas = CanvasPlace::of(&state.watching);
        if place.is_another_canvas(canvas) {
            state.watching.canvas += 1;
        }
        for command in place.way(Some(state.selected_channel), canvas) {
            self.apply(state, command);
        }
    }
}

/// What there still is of `place`: a canvas without the streams that ended;
/// any other place as it was, or nothing.
fn left_of(state: &ShellState, place: Place) -> Option<Place> {
    let Place::Party(party, PartyPlace::Canvas(canvas)) = place else {
        return is_there(state, place).then_some(place);
    };
    let apart: Vec<StreamName> = state.watching.apart().map(StreamView::name).collect();
    let left = canvas.left(CanvasPlace::of(&state.watching), &apart, |name| {
        streams::is_shared(state, name)
    });
    left.map(|left| Place::Party(party, PartyPlace::Canvas(left)))
}

/// Whether the window can still be brought to `place`. The fixture has the
/// channels and the rooms of one party, whichever of them is in view.
fn is_there(state: &ShellState, place: Place) -> bool {
    let Place::Party(party, part) = place else {
        return true;
    };
    let known = state.switcher.parties.iter().any(|tab| tab.id == party);
    known
        && match part {
            PartyPlace::Chat(channel) => state.text_channels.iter().any(|it| it.id == channel),
            PartyPlace::Room(room) => state.me.room.as_ref().is_some_and(|own| own.id == room),
            PartyPlace::Canvas(_) => left_of(state, place).is_some(),
            PartyPlace::Settings(_) => true,
        }
}
