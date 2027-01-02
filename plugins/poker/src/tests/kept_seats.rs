//! How long a seat is kept for somebody without chips where nobody can play.

use parties_plugin::server::Value;
use parties_plugin::text::Timed;
use poker_rules::{Deck, SEATS};

use super::support::{Game, Random, deal_next, seat};
use crate::session::{Person, Place, Session, Stake};
use crate::settings::Settings;
use crate::table::{PAUSE_MS, SEAT_KEPT_MS, Table};
use crate::talk::Next;

/// The times of all who sit there without chips.
fn out(game: &Game) -> Vec<Timed> {
    let seats = game.state().seats.into_iter();
    seats.filter_map(|one| one.out).collect()
}

/// Nine sit there with their pages open, and one of them has everything. One
/// lost it in the first hand, and the others later.
fn one_of_nine_has_everything(settings: &[(&str, Value)]) -> Game {
    deal_next([], 3);
    let mut game = Game::dealt(9, settings);
    for _ in 0..7 {
        game.fold();
    }
    game.all_in();
    while out(&game).len() < 8 {
        game.rest();
        game.all_in();
    }
    assert_eq!(game.state().seats.len(), SEATS);
    game
}

/// Else eight who do nothing keep everybody new away for ever.
#[test]
fn while_all_seats_are_taken_the_five_minutes_run_though_nobody_can_play() {
    for (again, waits_for) in [(true, Next::Players), (false, Next::Game)] {
        let mut game = one_of_nine_has_everything(&[("buy-in-again", Value::Toggle(again))]);
        game.rest();
        assert_eq!(game.state().next, waits_for);
        let mut times = out(&game);
        times.sort_by_key(|time| time.end_ms);
        assert!(times.iter().all(|time| time.paused_at_ms.is_none()));
        assert!(times[0].end_ms + 1_000 < times[1].end_ms, "{times:?}");

        let sat = game.state().seats;
        game.pass(times[0].end_ms - game.now() - 1);
        assert_eq!(game.state().seats.len(), SEATS);
        game.pass(1);
        assert_eq!(game.state().seats.len(), SEATS - 1);

        // A seat is free, and for the others the time stands still again.
        let now = game.now();
        assert!(out(&game).iter().all(|time| time.paused_at_ms == Some(now)));
        game.pass(24 * 60 * 60_000);
        assert_eq!(game.state().seats.len(), SEATS - 1);
        let winner = sat.iter().find(|one| one.chips > 0).expect("one of nine");
        assert_eq!(game.chips(winner.member), 9 * 2_000);

        // It is for somebody with chips: with nothing nobody takes it back.
        let gone = sat.iter().find(|one| game.sitting(one.member).is_none());
        let gone = gone.expect("one watches");
        assert_eq!(game.state_of(gone.member).you.sit_down, again);
        game.sit(20, gone.seat.number());
        assert_eq!(game.chips(20), 2_000);
        game.pass(PAUSE_MS);
        assert!(game.runs());
    }
}

/// An alarm may come later than it was asked for. What it does first ends the
/// last hand, so the time stands still: but by then it was over.
#[test]
fn a_late_alarm_takes_a_seat_whose_time_was_over_as_it_stands_still() {
    const TURN_MS: u64 = 30_000;
    let now = 1_790_000_000_000;
    let mut session = Session::new(now);
    for member in [1, 2, 3] {
        let mut person = Person::new(member);
        person.buy_in(2_000);
        let mut place = Place::new(seat(member as u8));
        // One more turn they let pass has them away.
        place.missed = 1;
        person.place = Some(place);
        session.people.push(person);
    }
    // The first lost all to the second, and has the seat for a second more
    // than the first turn of the next hand takes.
    session.people[0].chips = 0;
    session.people[1].chips = 4_000;
    session.people[0].stake = Stake::Played;
    session.people[1].stake = Stake::Played;
    let place = session.people[0].place.as_mut().expect("they sit");
    place.out_ms = SEAT_KEPT_MS - PAUSE_MS - TURN_MS - 1_000;
    assert!(session.is_sound());

    let mut table = Table::new(session, Settings::default(), now);
    for member in [1, 2, 3] {
        table.opened(member, member, now);
    }
    let deck = || Ok(Deck::in_order(Random(1).cards()).expect("every card once"));
    table.wake(now + PAUSE_MS, deck).expect("a hand");
    let state = table.telling().to(1);
    let turn_ends = state.hand.expect("a hand").time.end_ms;
    let out = state.seats[0].out.expect("no chips");
    assert_eq!(out.end_ms, turn_ends + 1_000);

    table.wake(turn_ends + 2_000, deck).expect("no new hand");
    // It goes when the end of that hand was shown.
    let shown = turn_ends + 2_000 + PAUSE_MS;
    assert_eq!(table.telling().to(1).seats.len(), 3);
    table.wake(shown, deck).expect("no new hand");
    let state = table.telling().to(1);
    assert_eq!(state.next, Next::Players);
    assert!(state.seats.iter().all(|one| one.member != 1), "{state:?}");
    assert!(state.you.sit_down);
}
