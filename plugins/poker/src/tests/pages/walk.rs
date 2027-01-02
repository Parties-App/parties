//! Random people who press what they see, and a page that reads what the walk
//! of the table tells. After every step a client takes each page, every text is
//! one, and where nothing moves all is where it belongs ([`holds`]).

use std::collections::BTreeMap;

use parties_plugin::client::Any;
use parties_plugin::server::Value;
use parties_plugin::testing::TestPage;
use parties_plugin::{MemberId, ViewId};

use super::belongs::holds;
use super::english::things;
use super::room::{Around, SIZES, sized};
use crate::page::Page;
use crate::table::PAUSE_MS;
use crate::talk::State;
use crate::tests::support::{Random, choice, deal_next, number};

const SESSIONS: u64 = if cfg!(debug_assertions) { 14 } else { 150 };
const STEPS: u64 = if cfg!(debug_assertions) { 120 } else { 500 };
const PEOPLE: u64 = 11;

/// The longest something moves while somebody is next.
const MOST_MS: u64 = 1_900;

/// Some of the places of a page, and one too small.
fn some_size(random: &mut Random) -> (f32, f32) {
    if random.once_in(12) {
        return (200.0, 200.0);
    }
    random.one_of(&SIZES).expect("a size")
}

/// How often something was seen in all sessions.
#[derive(Debug, Default)]
struct Seen {
    at_rest: u32,
    moving: u32,
    pressed: BTreeMap<String, u32>,
    showdowns: u32,
    hands: u64,
}

struct Walk {
    around: Around,
    random: Random,
    sizes: BTreeMap<MemberId, (f32, f32)>,
    /// What each page was told last, and when.
    told: BTreeMap<MemberId, (State, u64)>,
    seen: Seen,
}

#[test]
fn whatever_everybody_presses_all_comes_to_lie_where_it_belongs() {
    let mut seen = Seen::default();
    for seed in 0..SESSIONS {
        let mut walk = Walk::new(seed, seen);
        for _ in 0..STEPS {
            walk.step();
        }
        seen = walk.seen;
    }
    println!("{seen:?} in {SESSIONS} sessions of {STEPS} steps");
    assert!(seen.hands > SESSIONS && seen.showdowns > 10);
    assert!(seen.at_rest > 1_000 && seen.moving > 500);
    // Everything there is to press was pressed: in the short run what everybody
    // can press all the time.
    let often = [
        "sit down",
        "fold",
        "check",
        "call",
        "raise",
        "amount least",
        "amount half",
        "amount all",
        "slider",
        "open session",
        "close session",
        "session leave",
    ];
    let seldom = [
        "sit",
        "all in",
        "open raise",
        "close raise",
        "leave",
        "buy in",
        "play again",
        "back",
    ];
    let seldom = seldom.iter().filter(|_| !cfg!(debug_assertions));
    for key in often.iter().chain(seldom) {
        assert!(seen.pressed.contains_key(*key), "nobody pressed {key}");
    }
}

impl Walk {
    fn new(seed: u64, seen: Seen) -> Self {
        let mut random = Random(seed.wrapping_mul(0x9E37));
        deal_next([], seed);
        // Some tables are small and soon over, others long and full.
        let is_short = seed.is_multiple_of(3);
        let stacks: &[u64] = if is_short {
            &[200]
        } else {
            &[200, 2_000, 1_000_000]
        };
        let buys_in_again = !is_short && !random.once_in(4);
        let settings = [
            ("stack", number(random.one_of(stacks).expect("one"))),
            (
                "blinds",
                choice(random.one_of(&["20", "50", "100"]).expect("one")),
            ),
            ("time-to-act", number(10)),
            (
                "blinds-grow",
                choice(random.one_of(&["10", "off"]).expect("one")),
            ),
            ("buy-in-again", Value::Toggle(buys_in_again)),
        ];
        let mut walk = Self {
            around: Around::with(&settings),
            random,
            sizes: BTreeMap::new(),
            told: BTreeMap::new(),
            seen,
        };
        let people = match is_short {
            true => walk.random.between(2, 3),
            false => walk.random.between(4, PEOPLE),
        };
        for member in 1..=people {
            walk.opens(member);
            walk.around.press(
                member,
                if member <= 9 {
                    "sit down"
                } else {
                    "open session"
                },
            );
        }
        walk
    }

    fn opens(&mut self, member: MemberId) {
        self.around.open(member);
        let size = some_size(&mut self.random);
        // Everybody begins with a page on which one can sit down.
        let size = if self.told.contains_key(&member) {
            size
        } else {
            SIZES[0]
        };
        self.around.size(member, size);
        self.sizes.insert(member, size);
    }

    fn step(&mut self) {
        let open: Vec<_> = self.around.views.keys().copied().collect();
        let member = self.random.one_of(&open);
        match (self.random.between(0, 99), member) {
            (0..=1, Some(member)) => self.around.close(member),
            (2..=5, _) => {
                let member = self.random.between(1, PEOPLE);
                if !self.around.views.contains_key(&member) {
                    self.opens(member);
                }
            }
            (6..=9, Some(member)) => {
                let size = some_size(&mut self.random);
                self.around.size(member, size);
                self.sizes.insert(member, size);
            }
            (10, Some(member)) => {
                let is_still = self.random.once_in(2);
                let still = |page: &mut TestPage<Page>| page.change(|one| one.still = is_still);
                self.around.at(member, still);
            }
            (11, _) => self.restarts(),
            // Long enough that somebody lets two turns pass.
            (12, _) => self.around.pass(70_000),
            (13..=18, _) => self.presses_what_is_seldom(),
            (19..=75, _) => self.plays(),
            (76..=83, Some(member)) => self.presses(member, |_| true),
            _ => {
                let ms = match self.random.between(0, 9) {
                    0 => 11_000,
                    1..=3 => PAUSE_MS,
                    _ => 700,
                };
                let ms = self.random.between(1, ms);
                self.around.pass(ms);
            }
        }
        self.holds();
    }

    /// Whoever is next presses something of their turn.
    fn plays(&mut self) {
        let views = self.around.views.keys().copied();
        let next = views.into_iter().find(|member| {
            let state = self.around.told(*member);
            state.hand.and_then(|hand| hand.next()) == Some(*member)
        });
        match next {
            // Folding is for everybody in reach all the time.
            Some(member) => {
                let folds = self.random.once_in(8);
                self.presses(member, |key| {
                    folds || !(key == "fold" || key.contains("leave"))
                });
            }
            None => self.around.pass(self.random.0 % 900 + 1),
        }
    }

    /// What few people can press, and seldom.
    fn presses_what_is_seldom(&mut self) {
        for key in ["buy in", "play again", "back"] {
            let views = self.around.views.keys().copied();
            let mut has_it = views.filter(|member| {
                let page = self.around.page(*member);
                page.nodes().iter().any(|node| node.key == key)
            });
            if let Some(member) = has_it.next() {
                self.presses(member, |one| one == key);
            }
        }
    }

    /// Presses or slides something that is drawn.
    fn presses(&mut self, member: MemberId, may: impl Fn(&str) -> bool) {
        let page = self.around.page(member);
        let usable = page.nodes().iter().filter(|node| {
            let is_usable = match &node.element {
                Any::Button(button) => button.enabled,
                Any::Slider(slider) => slider.enabled,
                _ => false,
            };
            is_usable && may(&node.key)
        });
        let keys: Vec<_> = usable.map(|node| node.key.clone()).collect();
        let Some(key) = self.random.one_of(&keys.iter().collect::<Vec<_>>()) else {
            return;
        };
        let kind = match key.strip_prefix("sit ") {
            Some(seat) if seat != "down" => "sit",
            _ => key,
        };
        *self.seen.pressed.entry(kind.to_owned()).or_default() += 1;
        if key == "slider" {
            let share = self.random.between(0, 1_000) as f32 / 1_000.0;
            self.around.at(member, |page| {
                let Any::Slider(slider) = &page.node("slider").element else {
                    return;
                };
                let place = slider.least + (slider.most - slider.least) * share;
                page.slide("slider", place);
            });
        } else {
            self.around.press(member, key);
        }
    }

    fn restarts(&mut self) {
        if self.around.views.is_empty() || !self.random.once_in(3) {
            return;
        }
        let views = self.around.room.restart();
        for (member, view) in &mut self.around.views {
            *view = views[view];
            self.sizes.insert(*member, (960.0, 640.0));
        }
    }

    fn holds(&mut self) {
        let now = self.around.room.server().party().now();
        let read = self.random.next() as usize;
        for (at, (member, view)) in self.around.views.iter().enumerate() {
            let page = self.around.room.page(*view);
            // Every text of one of them: to write them takes the most time.
            if at == read % self.around.views.len() {
                things(page);
            }
            let Some(state) = page.look(|page, _| page.told().cloned()) else {
                continue;
            };
            let busy = page.look(|page, client| page.busy_ms(client.now()));
            if holds(page, self.sizes[member]) {
                self.seen.at_rest += 1;
                assert_eq!(busy, 0);
            } else {
                self.seen.moving += 1;
            }
            let is_same = self
                .told
                .get(member)
                .is_some_and(|(told, _)| *told == state);
            if !is_same {
                self.seen.showdowns += u32::from(page.shows("The cards decide."));
                self.seen.showdowns += u32::from(state.is_over());
                self.seen.hands += u64::from(state.turn.number == 0);
                self.told.insert(*member, (state, now));
            }
            // It is over soon, and that of a hand that ended before the next one.
            let (told, since) = &self.told[member];
            let most = match &told.hand {
                Some(hand) if told.is_over() => hand.time.end_ms,
                _ => since + MOST_MS,
            };
            assert!(
                busy == 0 || now + busy <= most,
                "{busy} ms after {} ms",
                now - since
            );
        }
    }
}

/// Reads what one page of another walk is told.
pub struct Reader {
    pub view: ViewId,
    page: TestPage<Page>,
    size: (f32, f32),
}

impl Reader {
    pub fn new(view: ViewId, member: MemberId, random: &mut Random) -> Self {
        let size = some_size(random);
        let mut page = TestPage::new(member);
        page.change(|context| sized(context, size));
        Self { view, page, size }
    }

    /// At this moment it is told these.
    pub fn reads<'a>(&mut self, now: u64, told: impl IntoIterator<Item = &'a State>) {
        let ms = now - self.page.look(|_, client| client.now());
        self.page.pass(ms);
        things(&self.page);
        holds(&self.page, self.size);
        for state in told {
            self.page.hear(state);
            things(&self.page);
            holds(&self.page, self.size);
        }
    }
}
