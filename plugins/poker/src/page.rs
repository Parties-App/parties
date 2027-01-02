//! A plain page, so that there is a package: it says what the line under the
//! channel says, and who sits with how much. Nothing can be pressed on it. The
//! page of `docs/design/specs/plugins.md` comes in its place.

use parties_plugin::client::build::{Align, TextRole, avatar, column, row, text};
use parties_plugin::client::{Client, ClientPart, Context, Event, EventOf, Node};

use crate::talk::{HandState, PokerTalk, State, line};

pub struct Page {
    state: Option<State>,
}

impl ClientPart for Page {
    type Talk = PokerTalk;
    type Act = ();

    fn open(_client: &mut Client<Self>) -> Self {
        Self { state: None }
    }

    fn update(&mut self, event: EventOf<Self>, _client: &mut Client<Self>) {
        if let Event::Said(state) = event {
            self.state = Some(state);
        }
    }

    fn page(&self, _context: &Context) -> Node<()> {
        let page = column().gap(12.0).padding(24.0);
        let Some(state) = &self.state else {
            return page.into();
        };
        let seats = state.seats.iter().map(|sitting| {
            row()
                .gap(12.0)
                .align(Align::Center)
                .with(avatar(sitting.member).width(32.0).height(32.0))
                .with(text(sitting.chips.to_string()))
        });
        let turn = state.hand.as_ref().and_then(HandState::next);
        let line = line(state.seats.len(), turn, &state.next);
        page.with(text(line).role(TextRole::Heading))
            .with_all(seats)
            .into()
    }
}
