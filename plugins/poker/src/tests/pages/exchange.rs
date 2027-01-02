//! The same hand twice, with other cards for the others: until the result is
//! told, a page has to be the same both times, whatever these cards make of it,
//! and so has the line under the channel, which one sees beside it.
//!
//! Random people play up to that hand and through it, with few chips, so that
//! most of them end with everybody all in. Meanwhile pages are opened and closed,
//! somebody sits down, buys in or leaves. What they do hangs on the same numbers
//! both times and on nothing else.

use parties_plugin::MemberId;
use parties_plugin::server::Value;
use poker_rules::Card;

use super::room::{Around, SIZES};
use crate::page::Page;
use crate::tests::support::{Random, choice, deal_next, dealt, number};

const GAMES: u64 = if cfg!(debug_assertions) { 24 } else { 150 };
/// So many who have a page of the wide table open and never sit down.
const WATCHERS: [MemberId; 2] = [21, 22];

/// What one page had at one moment, before it told the result.
#[derive(PartialEq)]
struct Look {
    step: u32,
    member: MemberId,
    page: String,
    line: Option<String>,
}

struct Played {
    looks: Vec<Look>,
    /// Who played the last hand, in the order in which they are dealt cards.
    players: Vec<MemberId>,
    decks: Vec<[Card; 52]>,
    result: String,
    is_run_out: bool,
}

struct Game {
    around: Around,
    random: Random,
    looks: Vec<Look>,
    step: u32,
}

/// Plays `hands` hands and looks at the last of them.
fn played(seed: u64, hands: usize, decks: &[[Card; 52]]) -> Played {
    let mut random = Random(seed);
    deal_next(decks.iter().copied(), seed);
    let settings = [
        ("stack", number(random.one_of(&[200, 400]).expect("one"))),
        ("blinds", choice("20")),
        ("blinds-grow", choice("10")),
        ("buy-in-again", Value::Toggle(random.once_in(2))),
    ];
    let mut around = Around::with(&settings);
    let players = random.between(2, 5);
    for member in (1..=players).chain(WATCHERS) {
        around.open(member);
        if member <= players {
            around.press(member, "sit down");
        }
    }
    let looks = Vec::new();
    let mut game = Game {
        around,
        random,
        looks,
        step: 0,
    };
    while game.hand() < hands {
        game.goes_on(false);
        assert!(game.step < 2_000, "{seed} comes to no hand {hands}");
    }
    for member in game.around.views.keys().copied().collect::<Vec<_>>() {
        let size = game.random.one_of(&SIZES).expect("a size");
        game.around.size(member, size);
        if game.random.once_in(2) && game.has(member, "open session") {
            game.around.press(member, "open session");
        }
    }
    let mut hand = None;
    while game.hand() == hands && !game.is_at_rest() {
        game.goes_on(true);
        game.looks();
        hand = game.around.told(WATCHERS[0]).hand.or(hand);
        assert!(game.step < 4_000, "{seed} comes to no end");
    }
    let hand = hand.expect("somebody was dealt cards");
    let dealer = hand.seen.table.dealer;
    let of_seat = |seat| {
        let mut players = hand.players.iter().filter(|player| player.seat == seat);
        players.next().map(|player| player.member)
    };
    Played {
        players: dealer.leftwards().filter_map(of_seat).collect(),
        decks: dealt(),
        result: game.around.bar(WATCHERS[0]).swap_remove(0),
        is_run_out: hand.run_out > 0,
        looks: game.looks,
    }
}

impl Game {
    fn hand(&self) -> usize {
        dealt().len()
    }

    /// The hand is over, and the last page has shown all of it.
    fn is_at_rest(&self) -> bool {
        let page = self.around.page(WATCHERS[0]);
        let busy = page.look(|page: &Page, client| page.busy_ms(client.now()));
        self.around.told(WATCHERS[0]).is_over() && busy == 0
    }

    fn has(&self, member: MemberId, key: &str) -> bool {
        let nodes = self.around.page(member).nodes().iter();
        nodes.clone().any(|node| node.key == key)
    }

    /// Whoever is next does something, or time passes.
    fn goes_on(&mut self, is_last: bool) {
        self.step += 1;
        let state = self.around.told(WATCHERS[0]);
        let next = state.hand.as_ref().and_then(|hand| hand.next());
        let Some(next) = next else {
            if is_last {
                self.something_else();
            } else {
                for member in 1..=5 {
                    for key in ["play again", "buy in", "sit down"] {
                        if self.around.views.contains_key(&member) && self.has(member, key) {
                            self.around.press(member, key);
                        }
                    }
                }
            }
            self.around.pass(self.random.between(50, 250));
            return;
        };
        let all: &[&str] = &["raise", "all in", "call", "check", "fold"];
        let calm: &[&str] = &["call", "check", "fold"];
        let keys = match self.random.between(0, 9) {
            0 => &all[4..],
            1..=5 => all,
            _ => calm,
        };
        let key = keys.iter().find(|key| self.has(next, key));
        let Some(key) = key else {
            // The bar is that of a page without a slider: everything else is there.
            self.around.press(next, "call");
            return;
        };
        if *key == "raise" {
            self.around.press(next, "amount all");
        }
        self.around.press(next, key);
        self.around.pass(self.random.between(1, 400));
    }

    /// What has nothing to do with the cards, and is told everybody.
    fn something_else(&mut self) {
        let guest = 30 + self.random.between(0, 2);
        let is_there = self.around.views.contains_key(&guest);
        match self.random.between(0, 7) {
            0 if is_there => self.around.close(guest),
            0 | 1 if !is_there => {
                self.around.open(guest);
                let size = self.random.one_of(&SIZES).expect("a size");
                self.around.size(guest, size);
            }
            // Of who is there now, by what was there when the hand ended.
            2 if is_there && self.has(guest, "sit down") => self.around.press(guest, "sit down"),
            3 if self.around.views.contains_key(&2) => self.around.close(2),
            4 if self.has(1, "session leave") => self.around.press(1, "session leave"),
            _ => {}
        }
    }

    fn looks(&mut self) {
        let room = &self.around.room;
        let line = room.server().party().status(room.activity());
        for member in self.around.views.keys() {
            let page = self.around.page(*member);
            let is_told = page.look(|page: &Page, _| page.tells_the_result());
            if !is_told {
                self.looks.push(Look {
                    step: self.step,
                    member: *member,
                    page: format!("{:?}", page.nodes()),
                    line: line.clone(),
                });
            }
        }
    }
}

/// The deck of a hand with other cards for all but one of those who play it, or
/// for all. What lies on the table is the same.
fn exchanged(deck: &[Card; 52], players: usize, but: usize, random: &mut Random) -> [Card; 52] {
    let mut deck = *deck;
    let first_left = 2 * players + 5;
    for at in (0..2 * players).filter(|at| at % players != but) {
        let other = random.between(first_left as u64, 51);
        deck.swap(at, other as usize);
    }
    deck
}

#[test]
fn until_the_result_is_told_a_page_is_the_same_whatever_the_others_have() {
    let (mut looks, mut run_out, mut others) = (0, 0, 0);
    for seed in 0..GAMES {
        let mut random = Random(seed + 1_000);
        let hands = random.between(1, 3) as usize;
        let first = played(seed, hands, &[]);
        let count = first.players.len();
        // One of them is looked at too, who has the same cards both times.
        let same = random.between(0, count as u64 - 1) as usize;
        let mut decks = first.decks.clone();
        decks[hands - 1] = exchanged(&decks[hands - 1], count, same, &mut random);
        let second = played(seed, hands, &decks);
        assert_eq!(first.players, second.players, "{seed}");
        let knows = |look: &&Look| {
            look.member == first.players[same] || !first.players.contains(&look.member)
        };
        let (ours, theirs) = (first.looks.iter(), second.looks.iter());
        let (ours, theirs): (Vec<_>, Vec<_>) =
            (ours.filter(knows).collect(), theirs.filter(knows).collect());
        assert_eq!(ours.len(), theirs.len(), "{seed}: told at another time");
        for (one, other) in ours.into_iter().zip(theirs) {
            assert_eq!(one.line, other.line, "game {seed}, step {}", one.step);
            assert!(
                one == other,
                "game {seed}, step {}, member {}:\n{}\n\n{}",
                one.step,
                one.member,
                one.page,
                other.page
            );
            looks += 1;
        }
        run_out += u64::from(first.is_run_out);
        others += u64::from(first.is_run_out && first.result != second.result);
    }
    println!("{looks} looks in {GAMES} games, {run_out} run out, {others} with another result");
    assert!(looks > GAMES * 30 && run_out > GAMES / 3 && others > GAMES / 6);
}
