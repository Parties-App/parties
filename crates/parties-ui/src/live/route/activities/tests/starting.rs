//! "Start": what is asked, what the row says until the party answered, and
//! what becomes of an answer that comes elsewhere.

use core::time::Duration;
use std::sync::Arc;

use parties_proto::limits::RateClass;

use super::party::face;
use super::*;
use crate::live::limits::MAX_STARTING_ACTIVITIES;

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
            RequestError::Conflict { message: message() },
            "It runs here already.",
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

/// What failed is forgotten with the menu that said it.
#[test]
fn a_failed_start_is_not_said_again() {
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    window.start(POKER);
    window.answers_start(Err(RequestError::TimedOut));
    window.go(Command::CloseMenus);
    window.press(ActivityCommand::OpenMenu);
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
}

/// The toolkit closed the menu, and its button opened it before any turn came.
#[test]
fn a_menu_that_opens_anew_says_no_old_refusal() {
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    window.start(POKER);
    window.answers_start(Err(denied()));
    assert_eq!(window.stands(POKER).0, ActivityStanding::Failed);
    window.press(ActivityCommand::OpenMenu);
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
    window.start(POKER);
    window.press(ActivityCommand::OpenMenu);
    assert_eq!(window.stands(POKER).0, ActivityStanding::Starting);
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
    window.party(|party| {
        let several = Arc::new(face((POKER, "Poker", "Cards"), 4));
        Arc::make_mut(&mut party.plugins.faces).insert(POKER.to_owned(), several);
        run(party, vec![before.clone()]);
    });
    window.press(ActivityCommand::OpenMenu);
    let rows = |window: &Window| -> Vec<ActivityStanding> {
        let rows = window.menu().rows.into_iter();
        let of_poker = rows.filter(|row| row.plugin == POKER);
        of_poker.map(|row| row.standing).collect()
    };
    let (runs, starting) = (ActivityStanding::Runs, ActivityStanding::Starting);
    window.start(POKER);
    assert_eq!(rows(&window), [runs, starting]);
    let others = activity(2, POKER, LOBBY, JONAS);
    window.party(|party| run(party, vec![before.clone(), others.clone()]));
    assert_eq!(rows(&window), [runs, runs, starting]);
    let own = activity(3, POKER, LOBBY, ME);
    window.party(|party| run(party, vec![before, others, own]));
    assert_eq!(
        rows(&window),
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

/// As many as the window follows, of all channels and parties together.
#[test]
fn a_start_beyond_the_bound_is_not_asked_for() {
    let mut window = Window::open();
    window.party(|party| {
        for number in 0..=MAX_STARTING_ACTIVITIES {
            let (id, name) = (format!("org.example.g{number}"), format!("Game {number}"));
            add(&mut party.plugins, (&id, &name, "One"), false);
        }
    });
    for number in 0..=MAX_STARTING_ACTIVITIES {
        window.start(&format!("org.example.g{number}"));
    }
    assert_eq!(window.asked.len(), MAX_STARTING_ACTIVITIES);
    assert_eq!(window.notices().len(), 1);
}
