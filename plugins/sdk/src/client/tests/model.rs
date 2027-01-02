//! Pages by chance, one after the other, against a plain model of what they
//! are: whatever a plugin builds within the limits is a page a client takes,
//! every key is the only one, and every press brings the value of its button.

use std::collections::{BTreeMap, BTreeSet};

use crate::client::build::{button, column, row, scene, stack, text};
use crate::client::handlers::{Done, Handlers, PRESS_MEANT_BEFORE_MS};
use crate::client::lay::{Laid, lay};
use crate::client::node::{Any, Node};
use crate::testing::checked;
use crate::wit::client::parties::plugin::ui::Element;

/// A thing of the model: what holds others, or a button with its value.
enum Thing {
    Holder(Option<String>, Vec<Thing>),
    Button(Option<String>, u64),
    Text,
}

struct Chance {
    seed: u64,
    /// The value of the next button: no two are the same.
    next: u64,
    left: usize,
}

impl Chance {
    fn below(&mut self, below: u64) -> u64 {
        let seed = self.seed.wrapping_mul(6_364_136_223_846_793_005);
        self.seed = seed.wrapping_add(1_442_695_040_888_963_407);
        (self.seed >> 33) % below
    }

    /// Few keys, so that many are there twice and most come again on the next
    /// page, under another parent and as another kind of thing. Some look like
    /// those that are made from a place, and some are too long.
    fn key(&mut self) -> Option<String> {
        Some(match self.below(8) {
            0 => "page.r0".to_owned(),
            1 => format!("card {}~2", self.below(4)),
            2 => "ключ ".repeat(self.below(60) as usize),
            3 | 4 => format!("card {}", self.below(12)),
            _ => return None,
        })
    }

    fn thing(&mut self, depth: usize) -> Thing {
        self.left = self.left.saturating_sub(1);
        match self.below(5) {
            0 => Thing::Text,
            1 | 2 if depth < 30 => {
                let count = self.below(6);
                let inner = (0..count).filter_map(|_| {
                    let has_room = self.left > 0;
                    has_room.then(|| self.thing(depth + 1))
                });
                let inner: Vec<_> = inner.collect();
                Thing::Holder(self.key(), inner)
            }
            _ => {
                self.next += 1;
                Thing::Button(self.key(), self.next)
            }
        }
    }

    fn page(&mut self) -> Thing {
        self.left = 300;
        let things = (0..8).map(|_| self.thing(1)).collect();
        Thing::Holder(self.key(), things)
    }
}

fn keyed<K>(node: Node<u64, K>, key: &Option<String>) -> Node<u64, K> {
    match key {
        Some(key) => node.key(key),
        None => node,
    }
}

fn node(thing: &Thing) -> Node<u64, Any> {
    match thing {
        Thing::Holder(key, inner) => {
            let inner = inner.iter().map(node);
            match inner.len() % 3 {
                0 => keyed(row().with_all(inner), key).into(),
                1 => keyed(column().with_all(inner), key).into(),
                _ => keyed(stack().with_all(inner), key).into(),
            }
        }
        Thing::Button(key, value) => keyed(button(value.to_string(), *value), key).into(),
        Thing::Text => text("text").into(),
    }
}

/// Every button in the page of the model, each once.
fn values(thing: &Thing, found: &mut BTreeSet<u64>) {
    match thing {
        Thing::Holder(_, inner) => inner.iter().for_each(|inner| values(inner, found)),
        Thing::Button(_, value) => assert!(found.insert(*value)),
        Thing::Text => {}
    }
}

/// The values of the buttons by the keys they got. The label says the value,
/// so this is what the user sees.
fn seen(laid: &Laid<u64>) -> BTreeMap<String, u64> {
    let buttons = laid.nodes.iter().filter_map(|node| match &node.element {
        Element::Button(button) => {
            let value = crate::testing::read(&button.label).parse();
            Some((node.key.clone(), value.expect("a number")))
        }
        _ => None,
    });
    buttons.collect()
}

#[test]
fn every_page_by_chance_can_be_shown_and_every_press_finds_its_button() {
    let mut chance = Chance {
        seed: 1,
        next: 0,
        left: 0,
    };
    let mut handlers = Handlers::default();
    let mut before = BTreeMap::new();
    let mut now = 0;
    let (mut keys_again, mut largest) = (0, 0);
    for _ in 0..500 {
        let thing = chance.page();
        let laid = lay(node(&thing));
        let keys: BTreeSet<&str> = laid.nodes.iter().map(|node| &*node.key).collect();
        assert_eq!(keys.len(), laid.nodes.len(), "a key is there twice");
        checked(laid.nodes.clone()).unwrap_or_else(|fault| panic!("{fault}"));
        largest = largest.max(laid.nodes.len());

        let shown = seen(&laid);
        let mut expected = BTreeSet::new();
        values(&thing, &mut expected);
        assert_eq!(shown.values().copied().collect::<BTreeSet<_>>(), expected);

        now += PRESS_MEANT_BEFORE_MS * 2;
        handlers.replace(laid.handlers, now);
        // All of these pages are longer apart than what was before counts.
        let keys = shown.keys().chain(before.keys());
        for key in keys {
            let meant = handlers.meant(&Done::Pressed(key.clone()), now);
            assert_eq!(meant, before.get(key).copied(), "{key}, at once");
            keys_again += usize::from(before.contains_key(key) && shown.contains_key(key));
        }
        let later = now + PRESS_MEANT_BEFORE_MS;
        for key in shown.keys().chain(before.keys()) {
            let meant = handlers.meant(&Done::Pressed(key.clone()), later);
            assert_eq!(meant, shown.get(key).copied(), "{key}, later");
        }
        before = shown;
    }
    assert!(keys_again > 1000 && largest > 200, "{keys_again} {largest}");
}

/// What has a key goes where it wants, and the others stay who they are when
/// something of another kind comes before them.
#[test]
fn a_thing_keeps_its_key_wherever_it_is() {
    let keys = |root: Node<u64>| -> Vec<String> {
        let laid = lay(root);
        laid.nodes.into_iter().map(|node| node.key).collect()
    };
    let in_the_deck = row()
        .with(scene(10.0, 10.0).with(text("A").key("ace")))
        .with(button("Call", 1))
        .with(row().with(button("Fold", 2)));
    let in_the_hand = row()
        .with(text("It is your turn"))
        .with(scene(10.0, 10.0))
        .with(button("Call", 1))
        .with(row().with(text("A").key("ace")).with(button("Fold", 2)));
    let before = keys(in_the_deck.into());
    let after = keys(in_the_hand.into());
    assert_eq!(
        before,
        ["page", "page.n0", "page.b0", "page.r0", "ace", "page.r0.b0"]
    );
    let of_both = before.iter().filter(|key| after.contains(key));
    assert_eq!(of_both.count(), before.len(), "{after:?}");
}

/// A page with as many nodes as there may be has room for its texts beside
/// its keys.
#[test]
fn the_keys_of_a_full_page_leave_room_for_its_texts() {
    let mut inner: Node<u64> = column()
        .with_all((0..1960).map(|_| text("x".repeat(90))))
        .into();
    for _ in 0..30 {
        inner = row().with(inner).into();
    }
    let laid = lay(inner);
    assert_eq!(laid.nodes.len(), 1991);
    checked(laid.nodes).unwrap_or_else(|fault| panic!("{fault}"));
}
