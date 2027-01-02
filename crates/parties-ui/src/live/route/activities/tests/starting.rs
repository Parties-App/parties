//! "Start": what is asked, what the row says until the party answered, and
//! what becomes of an answer that comes elsewhere.

use core::time::Duration;
use std::sync::Arc;

use parties_proto::limits::RateClass;

use super::party::face;
use super::*;
use crate::live::limits::{MAX_STARTING_ACTIVITIES, TOAST_LIFETIME};

#[test]
fn a_start_says_so_until_its_activity_is_here() {
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    assert_eq!(
        window.stands(POKER),
        (ActivityStanding::CanStart, "Cards".to_owned())
    );

    window.start(POKER);
    let starting = (ActivityStanding::Starting, "Starting".to_owned());
    assert_eq!(window.stands(POKER), starting);
    // A second press of the same button asks for nothing more.
    window.start(POKER);
    let (session, start) = window.asked_start();
    assert_eq!((start.party, start.room), (1, LOBBY));
    assert_eq!(start.plugin, POKER);

    // The party says that it began before it answers.
    window.party(|party| run(party, vec![activity(5, POKER, LOBBY, ME)]));
    let row = window.row(POKER);
    assert_eq!(
        (row.standing, row.activity),
        (ActivityStanding::Runs, Some(5))
    );
    assert_eq!(row.line, "Started by Mila");
    window.done(session, PluginDone::ActivityStarted(start, Ok(())));
    assert_eq!(window.notices(), [""; 0]);

    // It is over, and nothing of the start is left.
    window.party(|party| run(party, Vec::new()));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
}

#[test]
fn a_start_that_was_answered_is_over_without_an_activity() {
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    window.start(POKER);
    // It began and ended within a turn: nobody will say it began.
    window.answers_start(Ok(()));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
}

/// Each kind has words of its own, none of them the server's, and the button
/// is there again.
#[test]
fn a_refusal_is_said_in_its_row_by_its_kind() {
    let message = || "words of a server".to_owned();
    let refusals = [
        (denied(), "You may not start it here."),
        (
            RequestError::NotFound { message: message() },
            "It is not here any more.",
        ),
        (
            RequestError::Invalid { message: message() },
            "It is not here any more.",
        ),
        (
            RequestError::FailedPrecondition { message: message() },
            "You are not in this channel.",
        ),
        (
            RequestError::LimitExceeded { message: message() },
            "There is no room for it now.",
        ),
        (
            RequestError::RateLimited {
                retry_after: Duration::from_secs(1),
                class: RateClass::Admin,
            },
            "Too fast. Wait a moment.",
        ),
        (RequestError::Disconnected, "The connection was lost."),
        (RequestError::NotConnected, "The connection was lost."),
        (RequestError::TimedOut, "The party did not answer."),
        (
            RequestError::Internal { message: message() },
            "It did not start. Try again.",
        ),
    ];
    for (error, words) in refusals {
        let mut window = Window::open();
        window.press(ActivityCommand::OpenMenu);
        window.start(POKER);
        window.answers_start(Err(error));
        let (standing, line) = window.stands(POKER);
        assert_eq!((standing, &line[..]), (ActivityStanding::Failed, words));
        assert!(standing.starts());
        assert_eq!(window.notices(), [""; 0]);

        window.start(POKER);
        assert_eq!(window.stands(POKER).0, ActivityStanding::Starting);
        window.asked_start();
    }
}

/// The menu is closed, or is of another channel: a notice says it, and the row
/// is as new when the menu opens again.
#[test]
fn a_refusal_without_its_menu_is_a_notice() {
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    window.start(POKER);
    window.go(Command::CloseMenus);
    window.answers_start(Err(denied()));
    let said = ["Could not start Poker. You are not allowed to do that."];
    assert_eq!(window.notices(), said);
    window.press(ActivityCommand::OpenMenu);
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);

    window.start(POKER);
    let studio = [(MY_SESSION, ME, STUDIO)];
    window.party(|party| people(party, &studio));
    window.press(ActivityCommand::OpenMenu);
    assert_eq!(window.menu().room, RoomId(STUDIO));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
    window.answers_start(Err(denied()));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
    assert_eq!(window.notices().len(), 2);
}

/// What failed is forgotten with the menu that said it. The toolkit may close
/// the menu, and its button open it, before any turn comes.
#[test]
fn a_menu_that_opens_anew_says_no_old_refusal() {
    for has_turn in [true, false] {
        let mut window = Window::open();
        window.press(ActivityCommand::OpenMenu);
        window.start(POKER);
        window.answers_start(Err(denied()));
        assert_eq!(window.stands(POKER).0, ActivityStanding::Failed);
        if has_turn {
            window.go(Command::CloseMenus);
        }
        window.press(ActivityCommand::OpenMenu);
        assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
        window.start(POKER);
        window.press(ActivityCommand::OpenMenu);
        assert_eq!(window.stands(POKER).0, ActivityStanding::Starting);
    }
}

/// Two members pressed at once, and the other was first: the party tells of
/// that one before it refuses. Its row says enough, and when it is over by the
/// turn of the answer, this one can be started.
#[test]
fn a_start_another_was_before_leaves_no_refusal() {
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    window.start(POKER);
    let conflict = || RequestError::Conflict {
        message: String::new(),
    };
    window.party(|party| run(party, vec![activity(5, POKER, LOBBY, JONAS)]));
    window.answers_start(Err(conflict()));
    assert_eq!(window.stands(POKER).0, ActivityStanding::Runs);
    window.party(|party| run(party, Vec::new()));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);

    window.start(POKER);
    window.party(|party| run(party, vec![activity(6, POKER, LOBBY, JONAS)]));
    window.party(|party| run(party, Vec::new()));
    window.answers_start(Err(conflict()));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
    assert_eq!(window.notices(), [""; 0]);
    window.start(POKER);
    window.asked_start();
}

/// Where the party had no room, or the user no right, what changed that is not
/// told of the refusal itself.
#[test]
fn a_refusal_goes_when_what_it_says_may_have_changed() {
    let full = || RequestError::LimitExceeded {
        message: String::new(),
    };
    let elsewhere = || activity(1, MUSIC, STUDIO, JONAS);
    let mut window = Window::open();
    window.party(|party| run(party, vec![elsewhere()]));
    window.press(ActivityCommand::OpenMenu);
    window.start(POKER);
    window.answers_start(Err(full()));
    // One more makes no room.
    window.party(|party| run(party, vec![elsewhere(), activity(2, MUSIC, STUDIO, JONAS)]));
    assert_eq!(window.stands(POKER).0, ActivityStanding::Failed);
    window.party(|party| run(party, vec![activity(2, MUSIC, STUDIO, JONAS)]));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);

    window.start(POKER);
    window.answers_start(Err(denied()));
    assert_eq!(window.stands(POKER).0, ActivityStanding::Failed);
    window.party(|party| forbid(party, Permissions::USE_ACTIVITIES));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CannotStart);
    window.party(|party| allow(party, Permissions::USE_ACTIVITIES));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
}

/// Somebody else's activity elsewhere has nothing to do with the others.
#[test]
fn only_a_refusal_for_want_of_room_goes_with_what_took_it() {
    for error in [RequestError::TimedOut, denied()] {
        let mut window = Window::open();
        window.party(|party| run(party, vec![activity(1, MUSIC, STUDIO, JONAS)]));
        window.press(ActivityCommand::OpenMenu);
        window.start(POKER);
        window.answers_start(Err(error));
        let said = window.stands(POKER);
        assert_eq!(said.0, ActivityStanding::Failed);
        window.party(|party| run(party, Vec::new()));
        assert_eq!(window.stands(POKER), said);
    }
}

/// "Wait a moment" is said until the party takes another, and long enough to
/// be read.
#[test]
fn too_fast_is_said_for_its_moment() {
    let shortest = TOAST_LIFETIME;
    for wait in [Duration::from_millis(200), shortest * 2] {
        let mut window = Window::open();
        window.press(ActivityCommand::OpenMenu);
        window.start(POKER);
        window.answers_start(Err(RequestError::RateLimited {
            retry_after: wait,
            class: RateClass::Activity,
        }));
        let moment = i64::try_from(wait.max(shortest).as_millis()).unwrap();
        // A turn comes then by itself.
        assert_eq!(window.view.next_expiry(), Some(NOW + moment));
        rooms_upkeep(&mut window.view, &window.sources, NOW + moment - 1);
        assert_eq!(window.stands(POKER).0, ActivityStanding::Failed);
        rooms_upkeep(&mut window.view, &window.sources, NOW + moment);
        assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
        assert_eq!(window.view.next_expiry(), None);
    }
}

/// The request was lost with the connection after the party had it: the
/// activity is there once the session is back, and the row says so.
#[test]
fn a_start_that_had_arrived_runs_once_the_session_is_back() {
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    window.start(POKER);
    window.answers_start(Err(RequestError::Disconnected));
    assert_eq!(window.stands(POKER).0, ActivityStanding::Failed);
    window.party(|party| run(party, vec![activity(5, POKER, LOBBY, ME)]));
    assert_eq!(window.stands(POKER).0, ActivityStanding::Runs);
    window.party(|party| run(party, Vec::new()));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
}

/// The same of one that can run several times, whose row stays.
#[test]
fn a_start_that_had_arrived_leaves_no_refusal_beside_it() {
    let mut window = Window::open();
    window.party(|party| several(party, Vec::new()));
    window.press(ActivityCommand::OpenMenu);
    window.start(POKER);
    window.answers_start(Err(RequestError::TimedOut));
    assert_eq!(rows_of_poker(&window), [ActivityStanding::Failed]);
    window.party(|party| several(party, vec![activity(5, POKER, LOBBY, ME)]));
    let both = [ActivityStanding::Runs, ActivityStanding::CanStart];
    assert_eq!(rows_of_poker(&window), both);
}

/// Poker, four of which can run in a channel, and what runs.
fn several(party: &mut PartyData, activities: Vec<v2::Activity>) {
    let several = Arc::new(face((POKER, "Poker", "Cards"), 4));
    Arc::make_mut(&mut party.plugins.faces).insert(POKER.to_owned(), several);
    run(party, activities);
}

fn rows_of_poker(window: &Window) -> Vec<ActivityStanding> {
    let rows = window.menu().rows.into_iter();
    let of_poker = rows.filter(|row| row.plugin == POKER);
    of_poker.map(|row| row.standing).collect()
}

/// What another member starts meanwhile is not what the user asked for.
#[test]
fn a_start_waits_for_its_own_activity() {
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    window.start(POKER);
    window.party(|party| {
        let others = activity(4, POKER, STUDIO, JONAS);
        run(party, vec![others, activity(5, MUSIC, LOBBY, ME)]);
    });
    assert_eq!(window.stands(POKER).0, ActivityStanding::Starting);
}

/// The same of a plugin that runs several times in one channel: neither the one
/// of somebody else nor the one of the user that ran before is waited for.
#[test]
fn a_start_waits_for_its_own_activity_among_others_of_the_plugin() {
    let mut window = Window::open();
    let before = activity(1, POKER, LOBBY, ME);
    window.party(|party| several(party, vec![before.clone()]));
    window.press(ActivityCommand::OpenMenu);
    let (runs, starting) = (ActivityStanding::Runs, ActivityStanding::Starting);
    window.start(POKER);
    assert_eq!(rows_of_poker(&window), [runs, starting]);
    let others = activity(2, POKER, LOBBY, JONAS);
    window.party(|party| run(party, vec![before.clone(), others.clone()]));
    assert_eq!(rows_of_poker(&window), [runs, runs, starting]);
    let own = activity(3, POKER, LOBBY, ME);
    window.party(|party| run(party, vec![before, others, own]));
    assert_eq!(
        rows_of_poker(&window),
        [runs, runs, runs, ActivityStanding::CanStart]
    );
}

/// The party of the press is asked, whatever is in front by then, and a
/// session that is gone takes its start along.
#[test]
fn a_start_is_of_the_party_and_the_session_it_was_asked_in() {
    let mut window = Window::open();
    let other = session(9, 2, party_data("Old Guild"));
    window.sources.sessions.push(other);
    window.press(ActivityCommand::OpenMenu);
    window.start(POKER);
    window.view.front = Some(2);
    window.view.view = View::Party(PartyId(2));
    window.finish(Vec::new());
    assert_eq!(window.shown(), Activities::default());
    let (session, start) = window.asked_start();
    assert_eq!(session, window.sources.sessions[0].key);

    // A press that was made before the window went on is of its party too.
    window.start(MUSIC);
    assert_eq!(window.asked_start().0, session);

    window.sources.sessions[0].key = SessionKey(40);
    window.finish(Vec::new());
    window.view.front = Some(1);
    window.view.view = View::Party(PartyId(1));
    window.press(ActivityCommand::OpenMenu);
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
    let late = PluginDone::ActivityStarted(start, Err(RequestError::Disconnected));
    window.view.close_menus();
    window.done(session, late);
    assert_eq!(window.notices(), [""; 0], "nobody waits for it any more");
}

/// A window with one plugin more than it follows the start of.
fn with_many() -> Window {
    let mut window = Window::open();
    window.party(|party| {
        for number in 0..=MAX_STARTING_ACTIVITIES {
            let (id, name) = (one_of_many(number), format!("Game {number}"));
            add(&mut party.plugins, (&id, &name, "One"), false);
        }
    });
    window.press(ActivityCommand::OpenMenu);
    window
}

fn one_of_many(number: usize) -> String {
    format!("org.example.g{number}")
}

/// As many as the window follows, of all channels and parties together.
#[test]
fn a_start_beyond_the_bound_is_not_asked_for() {
    let mut window = with_many();
    for number in 0..=MAX_STARTING_ACTIVITIES {
        window.start(&one_of_many(number));
    }
    assert_eq!(window.asked.len(), MAX_STARTING_ACTIVITIES);
    assert_eq!(window.notices().len(), 1);
}

/// What failed is not under way, however much of it the menu says.
#[test]
fn what_failed_takes_no_room_from_another_start() {
    let mut window = with_many();
    for number in 0..MAX_STARTING_ACTIVITIES {
        window.start(&one_of_many(number));
        window.answers_start(Err(denied()));
    }
    let another = one_of_many(MAX_STARTING_ACTIVITIES);
    window.start(&another);
    assert_eq!(window.stands(&another).0, ActivityStanding::Starting);
    assert_eq!(window.stands(&one_of_many(0)).0, ActivityStanding::Failed);
    assert_eq!(window.notices(), [""; 0]);
}
