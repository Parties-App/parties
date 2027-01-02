//! Where each card, each pile of chips and each number belongs when nothing
//! moves: reckoned plainly from what the server part said, without what
//! happened before. A page at rest has to have exactly that.
//!
//! The places are those of the spec, written down once more in
//! [`scene`](super::scene); which of them has what is reckoned here.

use std::fmt::Write;

use parties_plugin::MemberId;
use parties_plugin::client::Any;
use parties_plugin::client::build::{Length, Picture};
use parties_plugin::testing::TestPage;
use poker_rules::{Card, Ending, PotWon, Seat, Stage};

use super::cards::{card, pixels};
use super::english::say;
use super::scene::{Point, Scene, scene};
use crate::page::Page;
use crate::talk::{Sitting, State};

/// What lies somewhere, as a line that can be compared and read.
fn lies(what: &str, (x, y): Point, degrees: f32) -> String {
    format!("{what} at {x:.1}, {y:.1} by {degrees}")
}

/// The same of what is no larger and no smaller than it should be.
fn lies_large(what: &str, (width, height): Point, at: Point, degrees: f32) -> String {
    lies(&format!("{what}, {width} by {height}"), at, degrees)
}

/// A card that does not count has a veil.
fn with_veil(picture: &str, is_pale: bool) -> String {
    format!("{picture}{}", if is_pale { " with a veil" } else { "" })
}

/// The table, and all places for cards, cards, chips and numbers on it.
pub fn found(page: &TestPage<Page>) -> Vec<String> {
    let nodes = page.nodes();
    let scene = nodes
        .iter()
        .find(|node| node.key == "table")
        .expect("a table");
    let things = scene.children.iter().map(|at| &nodes[*at as usize]);
    let found = things.map(|node| {
        let place = node.style.place.as_ref().expect("a place in the scene");
        let style = &node.style;
        assert!(
            style.motion.is_none() && style.entrance.is_none(),
            "{} at rest",
            node.key
        );
        let at = (place.x, place.y);
        if node.key.starts_with("card ") || node.key.starts_with("board ") {
            let card = card(page, &node.key);
            let what = with_veil(&card.picture, card.is_pale);
            return lies_large(&what, card.size, card.at, card.degrees);
        }
        if node.key == "cloth" || node.key.starts_with("slot ") {
            let size = pixels((style.width, style.height));
            return lies_large(&node.key, size, at, place.degrees);
        }
        let what = match &node.element {
            Any::Image(Picture::Packed(name)) => match style.height {
                // Where chips stand is where their lower edge is.
                Length::Pixels(high) => {
                    let at = (place.x, place.y + high / 2.0);
                    return lies(name, at, place.degrees);
                }
                ref other => panic!("{name} is {other:?} high"),
            },
            Any::Text(label) if node.key.starts_with("bet ") => say(&label.text),
            _ if node.key == "pot" => say(node.name.as_ref().expect("a name")),
            _ if ["dealer", "own"].contains(&&*node.key) => node.key.clone(),
            _ if node.key.starts_with("seat ") => node.key.clone(),
            _ => panic!("what is {}?", node.key),
        };
        lies(&what, at, place.degrees)
    });
    let mut found: Vec<_> = found.collect();
    found.sort_unstable();
    found
}

/// The chips as a plate writes them.
pub fn grouped(chips: u64) -> String {
    let text = chips.to_string();
    let (first, rest) = text.split_at((text.len() - 1) % 3 + 1);
    let rest = rest.as_bytes().chunks(3);
    rest.fold(first.to_owned(), |mut all, three| {
        let _ = write!(all, ",{}", String::from_utf8_lossy(three));
        all
    })
}

fn picture(card: Card) -> String {
    let (rank, suit) = (card.rank as usize, card.suit as usize);
    format!(
        "cards/{}{}.png",
        &"23456789tjqka"[rank..=rank],
        &"cdhs"[suit..=suit]
    )
}

fn chips(amount: u64, big: u64) -> &'static str {
    match amount {
        _ if amount <= big => "chips-single.png",
        _ if amount <= 5 * big => "chips-small.png",
        _ if amount <= 25 * big => "chips-middle.png",
        _ => "chips-large.png",
    }
}

pub struct Reckoned<'a> {
    state: &'a State,
    me: MemberId,
    scene: Scene,
    /// The seats as they are around the table.
    seats: Vec<Seat>,
    all: Vec<String>,
}

/// Where everything belongs on the page of this member and size. None on one
/// without a table.
pub fn reckoned(state: &State, me: MemberId, size: Point) -> Option<Vec<String>> {
    let taken = state.seats.len();
    let sits = state.seats.iter().find(|one| one.member == me);
    let scene = scene(size, taken, sits.is_some())?;
    let is_taken = |seat: Seat| state.seats.iter().any(|one| one.seat == seat);
    let all = (0..9).filter_map(Seat::new);
    let mut left = match taken {
        _ if scene.drawn == 0 => 0,
        0..=6 => scene.drawn - taken,
        _ if state.you.sit_down => 9,
        _ => 0,
    };
    let mut seats = Vec::new();
    for seat in all {
        if is_taken(seat) {
            seats.push(seat);
        } else if left > 0 {
            left -= 1;
            seats.push(seat);
        }
    }
    while sits.is_some_and(|own| seats[0] != own.seat) {
        seats.rotate_left(1);
    }
    let mut reckoned = Reckoned {
        state,
        me,
        scene,
        seats,
        all: Vec::new(),
    };
    reckoned.all();
    reckoned.all.sort_unstable();
    Some(reckoned.all)
}

impl Reckoned<'_> {
    fn all(&mut self) {
        self.seats();
        self.table();
        self.hand();
    }

    fn seats(&mut self) {
        for (seat, place) in self.seats.iter().zip(&self.scene.seats) {
            let mut sitting = self.state.seats.iter();
            let sitting = sitting.find(|one| one.seat == *seat);
            let (mut x, mut y) = place.at;
            if sitting.is_some() {
                y -= self.scene.ring;
            }
            let mut what = format!("seat {}", seat.number());
            if place.at.0.is_nan() {
                (x, y) = self.scene.own_plate;
                what = "own".to_owned();
            }
            self.all.push(lies(&what, (x, y), 0.0));
        }
    }

    /// The cloth, and on it a place for each card that is still to come.
    fn table(&mut self) {
        if let Some((at, size)) = self.scene.cloth {
            self.all.push(lies_large("cloth", size, at, 0.0));
        }
        let hand = self.state.hand.as_ref();
        let dealt = hand.map_or(0, |hand| hand.seen.table.board.len());
        for nth in dealt..5 {
            let slot = format!("slot {nth}");
            let at = self.scene.board[nth];
            self.all.push(lies_large(&slot, self.scene.card, at, 0.0));
        }
    }

    /// What one has in the hand, where there is a seat as well.
    fn own_plate(&mut self, own: &Sitting, has_hand: bool) {
        let is_plate = self.place(own.seat).at.0.is_nan();
        if has_hand && !is_plate {
            self.all.push(lies("own", self.scene.own_plate, 0.0));
        }
    }

    fn hand(&mut self) {
        let Some(hand) = &self.state.hand else { return };
        let table = &hand.seen.table;
        // Of the winners of the main pot all cards count that make their hand.
        let won = match &table.stage {
            Stage::Over(Ending::Showdown { won, .. }) => won.first(),
            _ => None,
        };
        let counts = won.map(counting);
        for (at, card) in table.board.iter().enumerate() {
            let (at, size) = (self.scene.board[at], self.scene.card);
            self.card(*card, (at, size), 0.0, counts.as_deref(), false);
        }
        for sitting in &self.state.seats {
            let is_player = hand
                .players
                .iter()
                .any(|player| (player.seat, player.member) == (sitting.seat, sitting.member));
            if is_player {
                self.of_seat(sitting, counts.as_deref());
            }
        }
        let big = table.big_blind;
        for seat in table.seats.iter().filter(|seat| seat.bet > 0) {
            let (x, y) = self.place(seat.seat).bet;
            self.all.push(lies(chips(seat.bet, big), (x, y), 0.0));
            let words = self.bet_words(seat.bet);
            self.all.push(lies(&words, (x, y + 11.0), 0.0));
        }
        let pot: u64 = table.pots.iter().map(|pot| pot.chips).sum();
        if pot > 0 {
            let words = format!("Pot, {}", grouped(pot));
            self.all.push(lies(chips(pot, big), self.scene.pot, 0.0));
            self.all.push(lies(&words, self.scene.pot_words, 0.0));
        }
        let deals = self.state.seats.iter().any(|one| {
            let player = crate::talk::Player {
                seat: one.seat,
                member: one.member,
            };
            one.seat == table.dealer && hand.players.contains(&player)
        });
        if deals {
            let disc = self.place(table.dealer).disc;
            self.all.push(lies("dealer", disc, 0.0));
        }
    }

    /// A number is written shorter when it is wider than what it has.
    fn bet_words(&self, chips: u64) -> String {
        let all = grouped(chips);
        let figures = chips.to_string().len();
        let commas = all.len() - figures;
        let wide = figures as f32 * 7.5 + commas as f32 * 3.4;
        if figures < 4 || wide <= self.scene.bet_room {
            return all;
        }
        let (letter, tenths) = if figures < 7 {
            ('k', chips / 100)
        } else {
            ('m', chips / 100_000)
        };
        if tenths < 1_000 && !tenths.is_multiple_of(10) {
            format!("{}.{}{letter}", tenths / 10, tenths % 10)
        } else {
            format!("{}{letter}", grouped(tenths / 10))
        }
    }

    fn place(&self, seat: Seat) -> super::scene::Seat {
        let at = self.seats.iter().position(|one| *one == seat);
        self.scene.seats[at.expect("it is drawn")]
    }

    fn of_seat(&mut self, sitting: &Sitting, counts: Option<&[Card]>) {
        let hand = self.state.hand.as_ref().expect("a hand");
        let table = &hand.seen.table;
        let mut views = table.seats.iter();
        let view = views
            .find(|view| view.seat == sitting.seat)
            .expect("they play");
        if let Some(own) = table.own.filter(|_| sitting.member == self.me) {
            let [lower, upper] = self.scene.own_cards;
            let size = self.scene.own_card;
            self.card(own.cards[0], (lower, size), -6.0, counts, view.folded);
            self.card(own.cards[1], (upper, size), 6.0, counts, view.folded);
            self.own_plate(sitting, !view.folded);
            return;
        }
        if view.folded {
            return;
        }
        let place = self.place(sitting.seat);
        let shown = match &table.stage {
            Stage::Over(Ending::BrokenOff) => return,
            Stage::Over(Ending::Showdown { shown, .. }) => {
                shown.iter().find(|shown| shown.seat == sitting.seat)
            }
            _ => None,
        };
        for (nth, degrees) in [-9.0, 8.0].into_iter().enumerate() {
            let side = nth as f32 - 0.5;
            match shown {
                Some(shown) => {
                    let (x, y) = place.faces;
                    let at = (x + side * self.scene.face_gap, y);
                    let size = self.scene.face;
                    self.card(shown.cards[nth], (at, size), 0.0, counts, false);
                }
                None => {
                    let (x, y) = place.backs;
                    let at = (x + side * self.scene.back_gap, y);
                    let back = self.scene.back;
                    self.all.push(lies_large("back.png", back, at, degrees));
                }
            }
        }
    }

    /// What counts is 8 higher, and all else 6 lower with a veil. Of a card less
    /// high than 62 it is as much less.
    fn card(
        &mut self,
        card: Card,
        ((x, y), size): (Point, Point),
        degrees: f32,
        counts: Option<&[Card]>,
        is_folded: bool,
    ) {
        let (by, is_pale) = match counts {
            None => (0.0, is_folded),
            Some(counts) if counts.contains(&card) && !is_folded => (-8.0, false),
            Some(_) => (6.0, true),
        };
        let at = (x, y + by * (size.1 / 62.0).min(1.0));
        let what = with_veil(&picture(card), is_pale);
        self.all.push(lies_large(&what, size, at, degrees));
    }
}

fn counting(won: &PotWon) -> Vec<Card> {
    let best = won.shares.iter().filter_map(|share| share.best);
    best.flat_map(|best| best.cards).collect()
}

/// What lies over what, from the lowest on: the table, the seats and the places
/// without a card, the cards that do not count, those that do, the chips, the
/// numbers with the plate of the own hand and the disc of the dealer, and a free
/// seat, which can be pressed.
fn lies_over_what_is_below(page: &TestPage<Page>) {
    let nodes = page.nodes().iter();
    let in_scene = nodes.filter_map(|node| Some((node, node.style.place.as_ref()?.above)));
    let mut all: Vec<(u8, i16, &str)> = Vec::new();
    for (node, above) in in_scene {
        let key = node.key.as_str();
        let layer = match key.split(' ').next().unwrap_or_default() {
            "cloth" => 0,
            "slot" => 1,
            // One that is free is no thing with a name.
            "seat" if node.name.is_none() => 6,
            "seat" => 1,
            "card" | "board" if card(page, key).is_pale => 2,
            "card" | "board" => 3,
            "pile" => 4,
            "pot" if key == "pot chips" => 4,
            "pot" | "bet" | "own" | "dealer" => 5,
            _ => panic!("what is {key}?"),
        };
        all.push((layer, above, key));
    }
    all.sort_unstable();
    for pair in all.windows(2) {
        let [(low, below, one), (high, above, other)] = pair else {
            continue;
        };
        assert!(
            low == high || below < above,
            "{one} at {below} and {other} at {above}"
        );
    }
}

/// Holds the page against what belongs on it, if nothing moves there.
pub fn holds(page: &TestPage<Page>, size: Point) -> bool {
    lies_over_what_is_below(page);
    let (state, me) = page.look(|page, client| (page.at_rest().cloned(), client.context().me.id));
    let Some(state) = state else { return false };
    let Some(reckoned) = reckoned(&state, me, size) else {
        return true;
    };
    let found = found(page);
    assert_eq!(found, reckoned, "for {me} at {size:?}: {state:#?}");
    true
}
