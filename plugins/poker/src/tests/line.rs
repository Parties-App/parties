//! The line of the activity under the channel, and what else goes out beside the
//! pages. Everybody sees it, also whoever has the page open: it may not say how
//! a hand ended while the cards still come there.

use parties_plugin::server::Value;
use poker_rules::{Action, Card, Deck};

use super::support::{Game, deal_next, deck, number, seat};
use crate::session::{Person, Place, Session, Stake};
use crate::settings::Settings;
use crate::table::{PAUSE_MS, SEAT_KEPT_MS, Table};
use crate::talk::{Act, Next, Press};

/// The first of two wins, loses, or shares with the other.
fn endings() -> [[Card; 52]; 3] {
    [
        deck(&["Kh Kc", "Ah Ac"], "Qd 9s 4h 2c 7s"),
        deck(&["Ah Ac", "Kh Kc"], "Qd 9s 4h 2c 7s"),
        deck(&["2c 3c", "2d 3d"], "Ah Kh Qh Jh Th"),
    ]
}

#[test]
fn the_line_says_who_is_next_or_what_is_waited_for() {
    let mut game = Game::new();
    assert_eq!(game.line(), "line-empty");
    game.sit(1, 0);
    assert_eq!(game.line(), "line-waiting");
    game.sit(2, 1);
    game.sit(3, 2);
    assert_eq!(game.line(), "line-between(players: 3)");
    game.pass(PAUSE_MS);
    assert_eq!(game.line(), "line-to-play(players: 3, next: 1)");
    game.fold();
    assert_eq!(game.line(), "line-to-play(players: 3, next: 2)");
    game.fold();
    assert_eq!(game.line(), "line-between(players: 3)");
    for member in [1, 2, 3] {
        game.press(member, Act::Leave);
    }
    assert_eq!(game.line(), "line-empty");
    game.restart(true);
    assert_eq!(game.line(), "line-empty", "a server that starts has none");
}

/// Two bet all they have, and nobody does anything any more. Until the end was
/// shown nothing differs, whoever won; then the line is right by itself, also
/// where no hand follows: the table is woken for the end of that time.
#[test]
fn nothing_beside_the_pages_says_who_won_before_the_end_was_shown() {
    for again in [true, false] {
        for (cards, follows) in endings().into_iter().zip([false, false, true]) {
            deal_next([cards], 1);
            let settings = [
                ("stack", number(200)),
                ("buy-in-again", Value::Toggle(again)),
            ];
            let mut game = Game::dealt(2, &settings);
            game.all_in();
            let time = game.state().hand.expect("its end is shown").time;
            assert!(time.end_ms > game.now() + PAUSE_MS, "with five cards");
            let follows_now = matches!(game.state().next, Next::Hand(_));
            assert_eq!(follows_now, follows, "it is known already");
            while game.now() < time.end_ms {
                assert_eq!(game.line(), "line-between(players: 2)");
                let party = game.server.party();
                assert!(party.posts().is_empty() && party.log().is_empty());
                game.pass(50.min(time.end_ms - game.now()));
            }
            let line = game.line();
            if follows {
                assert!(line.starts_with("line-to-play(players: 2"), "{line}");
            } else {
                assert_eq!(line, "line-waiting");
            }
        }
    }
}

/// Somebody is out, and their five minutes end while the cards of an all-in
/// come. If one of the two has everything now the time stands still, and if not
/// it runs on: a seat that is free all at once would say which.
#[test]
fn no_seat_goes_while_the_end_of_a_hand_is_shown() {
    let [_, loses, shares] = endings();
    for (cards, goes) in [(loses, false), (shares, true)] {
        let now = 1_790_000_000_000;
        let mut session = Session::new(now);
        for (member, chips) in [(1, 0), (2, 200), (3, 200)] {
            let mut person = Person::new(member);
            person.buy_in(200);
            (person.chips, person.stake) = (chips, Stake::Played);
            person.place = Some(Place::new(seat(member as u8)));
            session.people.push(person);
        }
        let place = session.people[0].place.as_mut().expect("they sit");
        place.out_ms = SEAT_KEPT_MS - PAUSE_MS - 2_000;
        let settings = Settings {
            stack: 200,
            ..Settings::default()
        };
        let mut table = Table::new(session, settings, now);
        for member in [1, 2, 3] {
            table.opened(member, member, now);
        }
        let deck = || Ok(Deck::in_order(cards).expect("every card once"));
        let dealt = now + PAUSE_MS;
        table.wake(dealt, deck).expect("a hand");
        for action in [Action::RaiseTo(200), Action::Call] {
            let state = table.telling().to(1);
            let next = state.hand.as_ref().and_then(|hand| hand.next());
            let press = Press {
                seen: state.turn,
                stack: 200,
                act: Act::Play(action),
            };
            table.press(next.expect("somebody is next"), press, dealt);
        }
        let shown = table.telling().to(1).hand.expect("its end").time.end_ms;
        let out = table.telling().to(1).seats[0].out.expect("no chips");
        assert!(out.end_ms < shown, "{out:?}");
        // Whatever wakes it meanwhile.
        for at in [out.end_ms, out.end_ms + 1_000, shown - 1] {
            table.wake(at, deck).expect("no new hand");
            assert_eq!(table.telling().to(1).seats.len(), 3);
        }
        table.wake(shown, deck).expect("what follows");
        assert_eq!(table.telling().to(1).seats.len(), if goes { 2 } else { 3 });
    }
}
