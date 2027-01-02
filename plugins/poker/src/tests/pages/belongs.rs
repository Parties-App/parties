//! Where each card, each pile of chips and each number belongs when nothing
//! moves: reckoned plainly from what the server part said, without what
//! happened before. A page at rest has to have exactly that.
//!
//! The places are those of the page ([`Spots`]); which of them has what is
//! reckoned anew here.

use std::fmt::Write;

use parties_plugin::MemberId;
use parties_plugin::client::Any;
use parties_plugin::client::build::{Length, Picture};
use parties_plugin::testing::TestPage;
use poker_rules::{Card, Ending, PotWon, Seat, Stage};

use super::english::say;
use crate::page::Page;
use crate::page::place::{Spots, Which};
use crate::talk::{Sitting, State};

/// What lies somewhere, as a line that can be compared and read.
fn lies(what: &str, (x, y): (f32, f32), degrees: f32, opacity: f32) -> String {
    format!("{what} at {x:.1}, {y:.1} by {degrees}, {opacity}")
}

/// All cards, chips and numbers in the scene of a page.
pub fn found(page: &TestPage<Page>) -> Vec<String> {
    let nodes = page.nodes();
    let scene = nodes
        .iter()
        .find(|node| node.key == "table")
        .expect("a table");
    let things = scene.children.iter().map(|at| &nodes[*at as usize]);
    let found = things.filter_map(|node| {
        let place = node.style.place.as_ref().expect("a place in the scene");
        let style = &node.style;
        assert!(
            style.motion.is_none() && style.entrance.is_none(),
            "{} at rest",
            node.key
        );
        let at = (place.x, place.y);
        let what = match &node.element {
            Any::Image(Picture::Packed(name)) if name.starts_with("table") => return None,
            Any::Image(Picture::Packed(name)) => match style.height {
                // Where chips stand is where their lower edge is.
                Length::Pixels(high) if name.starts_with("chips") => {
                    let at = (place.x, place.y + high / 2.0);
                    return Some(lies(name, at, place.degrees, style.opacity));
                }
                _ => name.clone(),
            },
            Any::Text(label) if node.key.starts_with("bet ") => say(&label.text),
            _ if node.key == "pot" => say(node.name.as_ref().expect("a name")),
            _ if node.key == "dealer" => {
                // Which seat it lies at is for the test of the places.
                return Some("dealer".to_owned());
            }
            _ => return None,
        };
        Some(lies(&what, at, place.degrees, style.opacity))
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
    spots: Spots,
    /// The seats as they are around the table.
    seats: Vec<Seat>,
    all: Vec<String>,
}

/// Where everything belongs on the page of this member and size. None on one
/// without a table.
pub fn reckoned(state: &State, me: MemberId, size: (f32, f32)) -> Option<Vec<String>> {
    let which = Which::of(size);
    if which == Which::Less {
        return None;
    }
    let taken = state.seats.len();
    let sits = state.seats.iter().find(|one| one.member == me);
    let spots = which.spots(taken, sits.is_some());
    let is_taken = |seat: Seat| state.seats.iter().any(|one| one.seat == seat);
    let all = (0..9).filter_map(Seat::new);
    let mut left = match taken {
        _ if !spots.has_free_seats => 0,
        0..=6 => 6 - taken,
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
        spots,
        seats,
        all: Vec::new(),
    };
    reckoned.all();
    reckoned.all.sort_unstable();
    Some(reckoned.all)
}

impl Reckoned<'_> {
    fn all(&mut self) {
        let Some(hand) = &self.state.hand else { return };
        let table = &hand.seen.table;
        // Of the winners of the main pot all cards count that make their hand.
        let won = match &table.stage {
            Stage::Over(Ending::Showdown { won, .. }) => won.first(),
            _ => None,
        };
        let counts = won.map(counting);
        for (at, card) in table.board.iter().enumerate() {
            let (at, high) = (self.spots.board[at], self.spots.card.1);
            self.card(*card, (at, high), 0.0, counts.as_deref(), false);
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
            self.all.push(lies(chips(seat.bet, big), (x, y), 0.0, 1.0));
            let words = self.bet_words(seat.bet);
            self.all.push(lies(&words, (x, y + 11.0), 0.0, 1.0));
        }
        let pot: u64 = table.pots.iter().map(|pot| pot.chips).sum();
        if pot > 0 {
            let words = format!("Pot, {}", grouped(pot));
            self.all
                .push(lies(chips(pot, big), self.spots.pot, 0.0, 1.0));
            self.all
                .push(lies(&words, self.spots.pot_words.0, 0.0, 1.0));
        }
        let deals = self.state.seats.iter().any(|one| {
            let player = crate::talk::Player {
                seat: one.seat,
                member: one.member,
            };
            one.seat == table.dealer && hand.players.contains(&player)
        });
        self.all.extend(deals.then(|| "dealer".to_owned()));
    }

    /// A number is written shorter when it is wider than what it has: 90, and in
    /// a row as much as the seat.
    fn bet_words(&self, chips: u64) -> String {
        let all = grouped(chips);
        let figures = chips.to_string().len();
        let commas = all.len() - figures;
        let wide = figures as f32 * 7.5 + commas as f32 * 3.4;
        let seat = self.spots.seat;
        let room = if seat.plate.is_some() {
            90.0
        } else {
            seat.all.0
        };
        if figures < 4 || wide <= 0.83 * room {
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

    fn place(&self, seat: Seat) -> crate::page::place::SeatSpots {
        let at = self.seats.iter().position(|one| *one == seat);
        self.spots.seats[at.expect("it is drawn")]
    }

    fn of_seat(&mut self, sitting: &Sitting, counts: Option<&[Card]>) {
        let hand = self.state.hand.as_ref().expect("a hand");
        let table = &hand.seen.table;
        let mut views = table.seats.iter();
        let view = views
            .find(|view| view.seat == sitting.seat)
            .expect("they play");
        if let Some(own) = table.own.filter(|_| sitting.member == self.me) {
            let [lower, upper] = self.spots.own_cards;
            let high = self.spots.own_card.1;
            self.card(own.cards[0], (lower, high), -6.0, counts, view.folded);
            self.card(own.cards[1], (upper, high), 6.0, counts, view.folded);
            return;
        }
        if view.folded {
            return;
        }
        let (size, place) = (self.spots.seat, self.place(sitting.seat));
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
                    let (x, y) = place.shown;
                    let at = (x + side * size.face_gap, y);
                    self.card(shown.cards[nth], (at, size.face.1), 0.0, counts, false);
                }
                None => {
                    let (x, y) = place.cards;
                    let at = (x + side * size.back_gap, y);
                    self.all.push(lies("back.png", at, degrees, 1.0));
                }
            }
        }
    }

    /// What counts is 8 higher, and all else 6 lower and pale. Of a card less
    /// high than 62 it is as much less.
    fn card(
        &mut self,
        card: Card,
        ((x, y), high): ((f32, f32), f32),
        degrees: f32,
        counts: Option<&[Card]>,
        is_folded: bool,
    ) {
        let (by, opacity) = match counts {
            _ if is_folded && counts.is_none() => (0.0, 0.35),
            None => (0.0, 1.0),
            Some(counts) if counts.contains(&card) && !is_folded => (-8.0, 1.0),
            Some(_) => (6.0, 0.35),
        };
        let at = (x, y + by * (high / 62.0).min(1.0));
        self.all.push(lies(&picture(card), at, degrees, opacity));
    }
}

fn counting(won: &PotWon) -> Vec<Card> {
    let best = won.shares.iter().filter_map(|share| share.best);
    best.flat_map(|best| best.cards).collect()
}

/// Holds the page against what belongs on it, if nothing moves there.
pub fn holds(page: &TestPage<Page>, size: (f32, f32)) -> bool {
    let (state, me) = page.look(|page, client| (page.at_rest().cloned(), client.context().me.id));
    let Some(state) = state else { return false };
    let Some(reckoned) = reckoned(&state, me, size) else {
        return true;
    };
    let found = found(page);
    assert_eq!(found, reckoned, "for {me} at {size:?}: {state:#?}");
    true
}
