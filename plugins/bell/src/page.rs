//! The page: the bell, who rang it, and the button.

use parties_plugin::client::build::{
    Align, Curve, Justify, TextRole, ThemeColor, button, column, icon, left, motion, place,
    progress, scene, text,
};
use parties_plugin::client::{Client, ClientPart, Context, Event, EventOf, Node};
use parties_plugin::text::message;

use crate::{Bell, BellTalk, Ring};

pub struct Page {
    bell: Bell,
}

impl ClientPart for Page {
    type Talk = BellTalk;
    type Act = Ring;

    fn open(_client: &mut Client<Self>) -> Self {
        Self {
            bell: Bell::default(),
        }
    }

    fn update(&mut self, event: EventOf<Self>, client: &mut Client<Self>) {
        match event {
            Event::Said(bell) => self.bell = bell,
            // When so many presses wait already, one more changes nothing.
            Event::Act(ring) => drop(client.send(&ring)),
            _ => {}
        }
    }

    fn page(&self, _context: &Context) -> Node<Ring> {
        // It swings to the other side with every ring.
        let side = if self.bell.rung.is_multiple_of(2) {
            -1.0
        } else {
            1.0
        };
        let bell = icon("bell")
            .width(72.0)
            .height(72.0)
            .ink(ThemeColor::Accent)
            .place(place(160.0 + side * 60.0, 80.0).turned(side * 20.0))
            .motion(motion(900).along(Curve::Settle));
        let last = match self.bell.last {
            Some(member) => message("rang")
                .member("who", member)
                .number("count", self.bell.rung),
            None => message("silent"),
        };
        let until_still = self
            .bell
            .swings
            .map(|swings| progress(message("swings"), left(swings)).width(200.0));
        let ring = button(message("ring"), Ring)
            .primary()
            .enabled(self.bell.swings.is_none());

        column()
            .gap(16.0)
            .padding(24.0)
            .align(Align::Center)
            .justify(Justify::Center)
            .with(scene(320.0, 160.0).width(320.0).height(160.0).with(bell))
            .with(text(last).role(TextRole::Heading).said())
            .with_all(until_still)
            .with(ring)
            .into()
    }
}
