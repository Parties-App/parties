//! Nobody is sent a card they may not know.
//!
//! A whole session is played twice, with decks that differ only in the cards
//! somebody cannot know at the end of it, or in the middle of a hand. Whatever
//! they were told, by any page and at any time, has to be the same; and for
//! somebody who watches so have the files, the log and the line under the
//! channel.

use std::collections::BTreeMap;

use parties_plugin::MemberId;
use parties_plugin::server::Value;
use poker_rules::{Action, Card, Ending, Raise, Stage, Street, Table};

use super::support::{Game, Random, deal_next, dealt, number, seat};
use crate::talk::{Act, State};

/// Sessions, each played again for everybody in it.
const SESSIONS: u64 = if cfg!(debug_assertions) { 8 } else { 200 };
/// Watches all the time.
const WATCHER: MemberId = 99;

/// What a session left behind.
struct Played {
    /// Everything each member was told, page after page.
    told: BTreeMap<MemberId, Vec<State>>,
    /// The file, the line and the log after each step.
    outside: Vec<(Option<Vec<u8>>, String, Vec<String>)>,
    /// How each hand stood at last, for a watcher, and who played it.
    hands: Vec<(Table, Vec<(MemberId, u8)>)>,
    /// How many people there were.
    people: u64,
}

/// Something for whoever is next, by what everybody knows.
fn some_action(random: &mut Random, state: &State) -> Option<Action> {
    let Stage::Next(choices) = state.hand.as_ref()?.seen.table.stage else {
        return None;
    };
    let usual = match choices.call {
        0 => Action::Check,
        _ => Action::Call,
    };
    Some(match (random.between(0, 9), choices.raise) {
        (0, _) => Action::Fold,
        (1, Raise::AllIn { to }) => Action::RaiseTo(to),
        (1, Raise::Between { most, .. }) => Action::RaiseTo(most),
        (2 | 3, Raise::Between { least, .. }) => Action::RaiseTo(least),
        _ => usual,
    })
}

/// The same session for the same seed, as long as everybody knows the same.
fn play(seed: u64, steps: u64, decks: Vec<[Card; 52]>) -> Played {
    deal_next(decks, seed);
    let random = &mut Random(seed);
    let people = random.between(2, 6);
    let act = [
        ("time-to-act", number(10)),
        ("buy-in-again", Value::Toggle(!random.once_in(4))),
    ];
    let mut game = Game::with(&act);
    game.open(WATCHER);
    for member in 1..=people {
        game.sit(member, (member * 2 % 9) as u8);
    }
    let mut played = Played {
        told: BTreeMap::new(),
        outside: Vec::new(),
        hands: Vec::new(),
        people,
    };
    for _ in 0..steps {
        let member = random.between(1, people);
        match random.between(0, 39) {
            0 if !game.pages_of(member).is_empty() => game.press(member, Act::Leave),
            1 => game.sit(member, random.between(0, 8) as u8),
            2 if !game.pages_of(member).is_empty() => game.press(member, Act::BuyIn),
            3 if !game.pages_of(member).is_empty() => game.press(member, Act::PlayAgain),
            4 => {
                keep_told(&mut played, &mut game, member);
                game.close(member);
            }
            5 => drop(game.open(member)),
            6 => game.press(WATCHER, Act::SitDown(seat(0))),
            7 => {
                (1..=people)
                    .chain([WATCHER])
                    .for_each(|one| keep_told(&mut played, &mut game, one));
                game.restart(random.once_in(2));
            }
            _ => {
                let state = game.state();
                let action = some_action(random, &state);
                let next = game.next().filter(|next| !game.pages_of(*next).is_empty());
                match (next, action) {
                    (Some(next), Some(action)) => game.press(next, Act::Play(action)),
                    _ => {
                        let ms = random.between(1, 8_000);
                        game.pass_and_look(ms, |game| write_down(&mut played, game));
                    }
                }
            }
        }
        // A watcher who sat down gets up again: they are to stay one.
        if game.sitting(WATCHER).is_some() {
            game.press(WATCHER, Act::Leave);
        }
        let file = std::fs::read(game.kept()).ok();
        played
            .outside
            .push((file, game.line(), game.server.party().log()));
        write_down(&mut played, &mut game);
    }
    (1..=people)
        .chain([WATCHER])
        .for_each(|one| keep_told(&mut played, &mut game, one));
    played
}

/// How the hand of now stands, in place of how it stood before. It has to be
/// called after everything that happens: an end that was missed shows cards
/// this test would take for hidden.
fn write_down(played: &mut Played, game: &mut Game) {
    if let Some(hand) = game.state().hand {
        let players = hand.players.iter();
        let players = players
            .map(|player| (player.member, player.seat.number()))
            .collect();
        assert!(played.hands.len() + 1 >= dealt().len(), "a hand was missed");
        played.hands.truncate(dealt().len() - 1);
        played.hands.push((hand.seen.table, players));
    }
}

fn keep_told(played: &mut Played, game: &mut Game, member: MemberId) {
    for page in game.pages_of(member) {
        let told = game
            .pages
            .get_mut(&page)
            .map(|page| std::mem::take(&mut page.told));
        let all = played.told.entry(member).or_default();
        all.extend(told.into_iter().flatten());
        // What a press of theirs goes by.
        let last = all.last().cloned();
        if let (Some(page), Some(last)) = (game.pages.get_mut(&page), last) {
            page.told.push(last);
        }
    }
}

/// The places in the deck of the cards somebody knows when the hand stands so:
/// their own, those on the table, and those that were shown. It is reckoned
/// from how cards are dealt, and not from what anybody was told.
fn known(table: &Table, players: &[(MemberId, u8)], member: MemberId) -> Vec<usize> {
    let order = table.dealer.leftwards().map(|seat| seat.number());
    let order: Vec<u8> = order
        .filter(|seat| players.iter().any(|player| player.1 == *seat))
        .collect();
    let count = order.len();
    let of_seat = |seat: u8| {
        let place = order
            .iter()
            .position(|other| *other == seat)
            .expect("they play");
        [place, count + place]
    };
    let own = players
        .iter()
        .filter(|player| player.0 == member)
        .map(|player| player.1);
    let is_shown = matches!(table.stage, Stage::Over(Ending::Showdown { .. }));
    let in_it = table.seats.iter().filter(|seat| is_shown && !seat.folded);
    let on_the_table = match table.street {
        Street::BeforeFlop => 0,
        Street::Flop => 3,
        Street::Turn => 4,
        Street::River => 5,
    };
    own.chain(in_it.map(|seat| seat.seat.number()))
        .flat_map(of_seat)
        .chain(2 * count..2 * count + on_the_table)
        .collect()
}

#[test]
fn what_somebody_is_told_is_the_same_whatever_the_cards_are_they_may_not_know() {
    let (mut hands, mut cut_off, mut shown) = (0, 0, 0);
    for seed in 0..SESSIONS {
        // Somewhere, so that many sessions stop in the middle of a hand.
        let steps = 120 + seed * 13 % 97;
        let first = play(seed, steps, Vec::new());
        let decks = dealt();
        assert_eq!(decks.len(), first.hands.len());
        hands += decks.len();
        for (table, _) in &first.hands {
            cut_off += usize::from(matches!(table.stage, Stage::Next(_)));
            shown += usize::from(matches!(table.stage, Stage::Over(Ending::Showdown { .. })));
        }
        let mut random = Random(!seed);
        for member in (1..=first.people).chain([WATCHER]) {
            let others = decks
                .iter()
                .zip(&first.hands)
                .map(|(deck, (table, players))| {
                    let known = known(table, players, member);
                    let hidden: Vec<_> = (0..52).filter(|place| !known.contains(place)).collect();
                    let mut cards: Vec<_> = hidden.iter().map(|place| deck[*place]).collect();
                    random.shuffle(&mut cards);
                    let mut other = *deck;
                    for (place, card) in hidden.into_iter().zip(cards) {
                        other[place] = card;
                    }
                    other
                });
            let others: Vec<_> = others.collect();
            assert!(others.is_empty() || others != decks);
            let second = play(seed, steps, others);
            let told = [&first, &second].map(|played| played.told.get(&member));
            assert!(told[0] == told[1], "seed {seed}, member {member}");
            if member == WATCHER {
                assert!(first.outside == second.outside, "seed {seed}");
            }
        }
    }
    println!("{hands} hands, {shown} with a showdown, {cut_off} that stopped in the middle");
    assert!(
        shown > hands / 10 && cut_off > hands / 20,
        "{shown}, {cut_off} of {hands}"
    );
}

/// Printed for a log, a state of somebody has none of their cards.
#[test]
fn a_state_that_is_printed_has_no_card_of_who_it_is_for() {
    let printed = [1, 2].map(|seed| {
        deal_next([], seed);
        let game = Game::dealt(2, &[]);
        let state = game.state_of(1);
        assert!(
            state
                .hand
                .as_ref()
                .expect("a hand")
                .seen
                .table
                .own
                .is_some()
        );
        format!("{state:?}")
    });
    assert_eq!(printed[0], printed[1]);
    assert!(!printed[0].contains("rank"));
}
