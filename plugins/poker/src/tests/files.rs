//! What is kept, and what of it is there after the server stopped.

use std::cell::RefCell;
use std::fs;

use parties_plugin::ActivityId;
use parties_plugin::server::{EventOf, Party, ServerPart};
use parties_plugin::testing::{TestParty, TestServer};

use super::support::{Game, Poker, deal_next, deck, number, seat};
use crate::server::{CLEANED_AFTER_MS, name};
use crate::session::{Person, Session, Stake};
use crate::table::{PAUSE_MS, SEAT_KEPT_MS};
use crate::talk::{Act, Next, PokerTalk, Press};

#[test]
fn a_session_outlives_the_server() {
    for killed in [false, true] {
        let mut game = Game::dealt(3, &[]);
        game.all_fold();
        game.press(1, Act::Leave);
        let before = game.state();
        game.restart(killed);
        let after = game.state();
        assert_eq!(after.session, before.session);
        assert_eq!(after.seats, before.seats);
        game.pass(PAUSE_MS);
        assert_eq!(game.state().players(), [2, 3]);
    }
}

/// Also the one who deals it is the same again.
#[test]
fn a_hand_that_ran_does_not_exist() {
    for killed in [false, true] {
        deal_next([], 3);
        let mut game = Game::dealt(3, &[]);
        game.all_fold();
        game.next_hand();
        let before = game.state();
        let dealer = before.hand.as_ref().expect("a hand").seen.table.dealer;
        game.raise(1_500);
        // The file is written in the middle of the hand.
        game.sit(4, 8);
        game.call();
        game.restart(killed);
        assert_eq!(
            [1, 2, 3].map(|member| game.chips(member)),
            [2_000, 1_990, 2_010]
        );
        assert_eq!(game.state().session.people[..3], before.session.people[..]);
        assert_eq!(game.state().hand, None);
        game.next_hand();
        let hand = game.state();
        assert_eq!(
            hand.hand.as_ref().expect("a hand").seen.table.dealer,
            dealer
        );
        assert!(hand.turn.hand > before.turn.hand, "and it is another hand");
    }
}

#[test]
fn who_left_in_that_hand_does_not_sit_afterwards() {
    let mut game = Game::dealt(3, &[]);
    game.press(3, Act::Leave);
    assert!(game.sitting(3).is_some());
    game.restart(true);
    assert_eq!(game.sitting(3), None);
    assert_eq!(game.balance(3), 0);
}

#[test]
fn who_does_not_come_back_after_a_start_has_five_minutes() {
    let mut game = Game::of(2, &[]);
    game.server.fail();
    game.pages.clear();
    game.open(1);
    assert!(game.sitting(1).expect("they sit").away.is_none());
    assert!(game.sitting(2).expect("the seat is kept").away.is_some());
    game.pass(SEAT_KEPT_MS);
    assert_eq!(game.sitting(2), None);
}

thread_local! {
    static KEPT: RefCell<Option<(String, Session)>> = const { RefCell::new(None) };
}

/// Another plugin in the folder of this one, which keeps what a test gives it.
struct Keeper;

impl ServerPart for Keeper {
    type Talk = PokerTalk;
    type Alarm = ();

    fn start(party: &mut Party<Self>) -> parties_plugin::Result<Self> {
        let (name, session) = KEPT.take().expect("something to keep");
        party.save(&name, &session)?;
        Ok(Self)
    }

    async fn hear(&mut self, _: EventOf<Self>, _: &mut Party<Self>) -> parties_plugin::Result {
        Ok(())
    }
}

/// Writes a session as the plugin does: there is nothing wrong with the file.
fn keep(party: &TestParty, activity: ActivityId, session: Session) {
    KEPT.set(Some((name(activity), session)));
    drop(TestServer::<Keeper>::new(party.clone()));
}

/// A damaged file, one that was cut off, one of something else, and one that
/// does not add up.
#[test]
fn a_session_that_cannot_be_read_begins_anew_and_the_log_says_so() {
    let unsound = |change: fn(&mut Session)| {
        let game = Game::of(2, &[]);
        let mut session = game.session();
        change(&mut session);
        assert!(!session.is_sound());
        let party = game.server.party().clone();
        keep(&party, game.activity, session);
        (party, game.activity)
    };
    let damaged = |change: fn(Vec<u8>) -> Vec<u8>| {
        let game = Game::of(2, &[]);
        let path = game.kept();
        let file = fs::read(&path).expect("it is kept");
        fs::write(&path, change(file)).expect("written");
        (game.server.party().clone(), game.activity)
    };
    for (party, activity) in [
        damaged(|mut file| {
            let last = file.len() - 1;
            file[last] ^= 1;
            file
        }),
        damaged(|file| file[..file.len() / 2].to_vec()),
        damaged(|_| Vec::new()),
        unsound(|session| session.people[0].chips += 1),
        unsound(|session| session.people[1].member = 1),
        unsound(|session| session.people[1].place = session.people[0].place.clone()),
        unsound(|session| session.level = 99),
        unsound(|session| session.people[0].stake = Stake::None),
        unsound(|session| {
            let person = |member| {
                let mut person = Person::new(member);
                person.buy_in(u64::MAX / 300);
                person
            };
            session.people = (0..200).map(person).collect();
        }),
    ] {
        let mut server = Poker::new(party.clone());
        assert_eq!(party.log().len(), 1, "{:?}", party.log());
        let page = server.open(activity, 1);
        let state = server.told(page).pop().expect("it is told");
        assert!(state.seats.is_empty() && state.session.people.is_empty());
        // And it is played on.
        let press = Press {
            seen: state.turn,
            stack: state.terms.stack,
            act: Act::SitDown(seat(0)),
        };
        server.say(page, &press);
        assert_eq!(server.told(page).pop().expect("told").seats.len(), 1);
        server.restart();
        assert_eq!(party.log().len(), 1, "the next file is a good one");
    }
}

#[test]
fn an_activity_that_ends_takes_its_file_with_it() {
    let mut game = Game::dealt(2, &[]);
    assert!(game.kept().exists());
    game.server.end_activity(game.activity);
    assert!(!game.kept().exists());
    game.server.pass(10 * PAUSE_MS);
    assert!(game.server.party().log().is_empty());
}

#[test]
fn files_of_activities_that_are_no_more_go_after_the_start() {
    let mut game = Game::of(1, &[]);
    let folder = game.server.party().folder();
    for other in [name(5), name(game.activity) + ".new", "notes".to_owned()] {
        fs::write(folder.join(other), b"something").expect("written");
    }
    game.restart(true);
    game.pass(CLEANED_AFTER_MS - 1);
    assert_eq!(fs::read_dir(&folder).expect("the folder").count(), 4);
    game.pass(1);
    let left = fs::read_dir(&folder).expect("the folder");
    let mut left: Vec<_> = left
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["notes", &name(game.activity)]);
}

/// The server began with a new database, and counts its activities anew.
#[test]
fn a_new_activity_does_not_take_over_a_file_of_its_number() {
    let mut game = Game::of(2, &[]);
    let next = name(game.activity + 4);
    fs::copy(game.kept(), game.server.party().folder().join(&next)).expect("copied");
    game.server.end_activity(game.activity);
    let activity = loop {
        let activity = game.server.start_activity(1, 1).expect("an activity");
        if name(activity) == next {
            break activity;
        }
        game.server.end_activity(activity);
    };
    let page = game.server.open(activity, 1);
    assert!(game.server.told(page)[0].session.people.is_empty());
}

/// A full disk: everybody plays on, and what could be kept is kept later.
#[test]
fn a_file_that_cannot_be_written_stops_nobody() {
    let mut game = Game::of(2, &[]);
    let beside = game.kept().with_file_name(name(game.activity) + ".new");
    let before = fs::read(game.kept()).expect("it is kept");
    fs::create_dir(&beside).expect("its place is taken");
    deal_next([deck(&["As Ah", "7c 2d"], "Ks Kh Kd 9c 4s")], 5);
    game.pass(PAUSE_MS);
    game.raise(2_000);
    game.call();
    assert_eq!(game.chips(2), 4_000);
    assert!(!game.server.party().log().is_empty());
    assert_eq!(fs::read(game.kept()).expect("the old one"), before);
    fs::remove_dir(&beside).expect("there is room again");
    // Anything that happens.
    game.open(7);
    assert_ne!(fs::read(game.kept()).expect("the new one"), before);
    game.restart(true);
    assert_eq!((game.chips(1), game.chips(2)), (0, 4_000));
    assert_eq!(game.state().next, Next::Players);
}

/// What goes wrong at one table, whose file cannot be written, keeps nothing
/// from another.
#[test]
fn every_table_hears_of_the_settings_when_one_has_a_fault() {
    let mut game = Game::of(1, &[]);
    let _ = game.server.party().clone().channel(2, "Kitchen", true);
    let second = game.server.start_activity(2, 1).expect("another channel");
    let page = game.server.open(second, 5);
    let beside = game.kept().with_file_name(name(game.activity) + ".new");
    fs::create_dir(&beside).expect("its place is taken");
    game.press(1, Act::Leave);
    game.pass(2 * PAUSE_MS);
    let _ = game.server.told(page);
    let faults = game.server.party().log().len();
    game.set(&[("stack", number(7_000))]);
    assert_eq!(game.server.party().log().len(), faults + 1);
    let state = game.server.told(page).pop().expect("it is told");
    assert_eq!(state.terms.stack, 7_000);
}

/// So a press for a hand of before is late in the next run too.
#[test]
fn no_hand_has_the_number_of_one_of_an_earlier_run() {
    let mut game = Game::of(2, &[]);
    let mut last = 0;
    for _ in 0..3 {
        for _ in 0..4 {
            game.next_hand();
            let turn = game.state().turn;
            assert!(turn.hand > last, "{} after {last}", turn.hand);
            last = turn.hand;
            game.all_fold();
        }
        game.restart(true);
    }
}
