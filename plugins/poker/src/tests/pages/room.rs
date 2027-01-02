//! A table at which everybody plays by what is drawn on their page.

use std::collections::BTreeMap;

use parties_plugin::client::{Any, Context};
use parties_plugin::server::Value;
use parties_plugin::testing::{TestPage, TestParty, TestRoom};
use parties_plugin::{MemberId, ViewId};
use poker_rules::Card;

use super::english::{read_out, things};
use crate::page::Page;
use crate::server::Server;
use crate::table::PAUSE_MS;
use crate::talk::State;
use crate::tests::support::{Stacked, deal_next};

pub type Room = TestRoom<Server<Stacked>, Page>;

/// The places of the three pages, the wide one without the session first.
pub const SIZES: [(f32, f32); 4] = [
    (960.0, 640.0),
    (1_100.0, 700.0),
    (400.0, 708.0),
    (340.0, 404.0),
];
pub const WIDE: (f32, f32) = SIZES[0];
pub const BESIDE: (f32, f32) = SIZES[1];
pub const UPRIGHT: (f32, f32) = SIZES[2];
pub const SMALL: (f32, f32) = SIZES[3];

pub struct Around {
    pub room: Room,
    pub views: BTreeMap<MemberId, ViewId>,
}

impl Around {
    pub fn with(settings: &[(&str, Value)]) -> Self {
        let party = settings
            .iter()
            .fold(TestParty::new(), |party, (key, value)| {
                party.setting(key, value.clone())
            });
        Self {
            room: Room::new(party),
            views: BTreeMap::new(),
        }
    }

    /// The members from 1 on sit at the seats from 0 on, by pressing them. When
    /// six sit, no free seat is drawn and the bar gives the next one.
    pub fn of(players: u64, settings: &[(&str, Value)]) -> Self {
        let mut around = Self::with(settings);
        for member in 1..=players {
            around.open(member);
            let key = match member {
                1..=6 => format!("sit {}", member - 1),
                _ => "sit down".to_owned(),
            };
            around.press(member, &key);
        }
        around
    }

    /// The same with the first hand, of this deck. The seat 0 deals.
    pub fn dealt(players: u64, deck: [Card; 52], settings: &[(&str, Value)]) -> Self {
        deal_next([deck], 1);
        let mut around = Self::of(players, settings);
        around.pass(PAUSE_MS);
        around
    }

    pub fn open(&mut self, member: MemberId) {
        let view = self.room.open(member);
        self.views.insert(member, view);
    }

    pub fn close(&mut self, member: MemberId) {
        let view = self.views.remove(&member).expect("an open page");
        self.room.close(view);
    }

    pub fn page(&self, member: MemberId) -> &TestPage<Page> {
        self.room.page(self.views[&member])
    }

    pub fn at<T>(&mut self, member: MemberId, act: impl FnOnce(&mut TestPage<Page>) -> T) -> T {
        self.room.at(self.views[&member], act)
    }

    pub fn press(&mut self, member: MemberId, key: &str) {
        self.at(member, |page| page.press(key));
    }

    /// Presses these one after the other, each with a moment to look.
    pub fn presses(&mut self, all: &[(MemberId, &str)]) {
        for (member, key) in all {
            self.press(*member, key);
            self.pass(300);
        }
    }

    pub fn pass(&mut self, ms: u64) {
        self.room.pass(ms);
    }

    /// Until nothing moves any more on this page.
    pub fn comes_to_rest(&mut self, member: MemberId) {
        let busy = self
            .page(member)
            .look(|page, client| page.busy_ms(client.now()));
        self.pass(busy);
    }

    pub fn size(&mut self, member: MemberId, size: (f32, f32)) {
        self.at(member, |page| page.change(|context| sized(context, size)));
    }

    pub fn read(&self, member: MemberId) -> Vec<String> {
        read_out(self.page(member))
    }

    pub fn reads(&self, member: MemberId, words: &str) -> bool {
        self.read(member).iter().any(|one| one == words)
    }

    /// The words of the thing with this key. None where there is none.
    pub fn words(&self, member: MemberId, key: &str) -> Option<String> {
        let things = things(self.page(member)).into_iter();
        let mut things = things.filter(|thing| thing.key == key);
        things.next().and_then(|thing| thing.words)
    }

    /// The name of a seat on this page.
    pub fn seat(&self, member: MemberId, seat: u8) -> String {
        name(self.page(member), &format!("seat {seat}"))
    }

    /// What the bar says: its texts, and the labels of its buttons.
    pub fn bar(&self, member: MemberId) -> Vec<String> {
        let page = self.page(member);
        below(page, "bar")
            .into_iter()
            .filter_map(|at| {
                let node = &page.nodes()[at];
                let text = match &node.element {
                    Any::Text(label) => &label.text,
                    Any::Button(button) => &button.label,
                    _ => return None,
                };
                Some(super::english::say(text))
            })
            .collect()
    }

    /// What the server part told this page last.
    pub fn told(&self, member: MemberId) -> State {
        let state = self.page(member).look(|page, _| page.told().cloned());
        state.expect("it was told something")
    }
}

pub fn sized(context: &mut Context, (width, height): (f32, f32)) {
    context.place.width = width;
    context.place.height = height;
}

pub fn name(page: &TestPage<Page>, key: &str) -> String {
    let name = page.node(key).name.as_ref();
    super::english::say(name.expect("a name"))
}

/// Everything in the node with this key, in the order of the page.
pub fn below(page: &TestPage<Page>, key: &str) -> Vec<usize> {
    let nodes = page.nodes();
    let at = nodes.iter().position(|node| node.key == key);
    let mut open = vec![at.unwrap_or_else(|| panic!("nothing has the key {key}"))];
    let mut all = Vec::new();
    while let Some(at) = open.pop() {
        all.push(at);
        let children = nodes[at].children.iter().rev();
        open.extend(children.map(|child| *child as usize));
    }
    all
}
