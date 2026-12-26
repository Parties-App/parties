//! Going back and forward: the fixture's side of `model::history`.

use super::{FixtureCore, streams};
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
        let next = self.history.step(direction, |place| is_there(state, place));
        let left = next.map(|place| match place {
            Place::Party(party, PartyPlace::Canvas(canvas)) => {
                let left = left_of(state, canvas).unwrap_or(canvas);
                Place::Party(party, PartyPlace::Canvas(left))
            }
            other => other,
        });
        if let Some(left) = left {
            self.history.is_left_with(left);
        }
        let canvas = CanvasPlace::of(&state.watching);
        if left.is_some_and(|place| place.is_another_canvas(canvas)) {
            state.watching.canvas += 1;
        }
        let way = left.map(|place| place.way(Some(state.selected_channel), canvas));
        for command in way.into_iter().flatten() {
            self.apply(state, command);
        }
    }
}

/// What there still is of a canvas.
fn left_of(state: &ShellState, canvas: CanvasPlace) -> Option<CanvasPlace> {
    let apart: Vec<StreamName> = state.watching.apart().map(StreamView::name).collect();
    canvas.left(CanvasPlace::of(&state.watching), &apart, |name| {
        streams::is_shared(state, name)
    })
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
            PartyPlace::Canvas(canvas) => left_of(state, canvas).is_some(),
            PartyPlace::Settings(_) => true,
        }
}
