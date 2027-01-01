//! "End for everybody": the question, what it ends, and who hears of it.

use super::*;
use crate::live::limits::MAX_ENDING_ACTIVITIES;

/// The window of whoever leads the channels, with Poker of Jonas and Music of
/// Jonas in the channel of both.
fn leads() -> Window {
    let mut window = Window::open();
    window.party(|party| {
        allow(party, Permissions::MANAGE_CHANNELS);
        run(
            party,
            vec![
                activity(1, POKER, LOBBY, JONAS),
                activity(2, MUSIC, LOBBY, JONAS),
            ],
        );
    });
    window
}

fn question_of(window: &Window) -> Option<(String, String)> {
    match window.state().prompt {
        Some(Prompt::Confirm(confirm)) => Some((confirm.title, confirm.body)),
        None => None,
        other => panic!("another question: {other:?}"),
    }
}

#[test]
fn it_asks_when_others_are_there_and_says_how_many() {
    let mut window = leads();
    window.press(ActivityCommand::End(of_party(1)));
    let (title, body) = question_of(&window).expect("it asks");
    assert_eq!(title, "End Poker for everybody?");
    assert_eq!(body, "It stops for all 2 people in Lobby.");
    assert_eq!(window.asked, []);

    // It says who is there now.
    window.party(|party| {
        let there = [(MY_SESSION, ME, LOBBY), (71, JONAS, LOBBY), (72, 9, LOBBY)];
        people(party, &there);
    });
    let (_, body) = question_of(&window).expect("it still asks");
    assert_eq!(body, "It stops for all 3 people in Lobby.");
    // Nobody is there but one of the two devices of the user.
    window.party(|party| people(party, &[(MY_SESSION, ME, LOBBY), (74, ME, LOBBY)]));
    let (_, body) = question_of(&window).expect("it is under a finger");
    assert_eq!(body, "It stops for the one person in Lobby.");
    window.party(|party| people(party, &[(MY_SESSION, ME, STUDIO)]));
    let (_, body) = question_of(&window).expect("it is under a finger");
    assert_eq!(body, "Nobody is in Lobby now.");

    window.go(Command::AcceptPrompt);
    assert_eq!(question_of(&window), None);
    assert_eq!(window.asked_end().1.activity, 1);
}

#[test]
fn it_ends_at_once_what_plays_sound_and_where_nobody_else_is() {
    let mut window = leads();
    window.press(ActivityCommand::End(of_party(2)));
    assert_eq!(question_of(&window), None);
    assert_eq!(window.asked_end().1.activity, 2);

    window.party(|party| people(party, &[(MY_SESSION, ME, LOBBY), (74, ME, LOBBY)]));
    window.press(ActivityCommand::End(of_party(1)));
    assert_eq!(question_of(&window), None);
    assert_eq!(window.asked_end().1.activity, 1);
}

/// It ends by itself, or the right goes: nothing is left to answer.
#[test]
fn the_question_closes_with_what_it_asks_about() {
    let changes: [fn(&mut PartyData); 2] = [
        |party| run(party, vec![activity(3, POKER, LOBBY, JONAS)]),
        |party| forbid(party, Permissions::MANAGE_CHANNELS),
    ];
    for change in changes {
        let mut window = leads();
        window.press(ActivityCommand::End(of_party(1)));
        window.party(change);
        assert_eq!(question_of(&window), None);
        window.go(Command::AcceptPrompt);
        assert_eq!(window.asked, [], "no other is ended for it");

        // The news and the answer come in one turn.
        let mut window = leads();
        window.press(ActivityCommand::End(of_party(1)));
        change(data(&mut window.sources));
        window.go(Command::AcceptPrompt);
        assert_eq!(window.asked, []);
    }
    // And with its session.
    let mut window = leads();
    window.press(ActivityCommand::End(of_party(1)));
    window.sources.sessions.clear();
    window.finish(Vec::new());
    assert!(window.view.prompt.is_none());
}

/// Whatever is in front by then.
#[test]
fn the_question_ends_what_it_asked_about() {
    let mut window = leads();
    let mut other = party_data("Old Guild");
    allow(&mut other, Permissions::MANAGE_CHANNELS);
    run(&mut other, vec![activity(1, POKER, LOBBY, JONAS)]);
    window.sources.sessions.push(session(9, 2, other));
    window.press(ActivityCommand::End(of_party(1)));
    window.view.front = Some(2);
    window.view.view = View::Party(PartyId(2));
    window.go(Command::AcceptPrompt);
    let (asked, end) = window.asked_end();
    assert_eq!(asked, window.sources.sessions[0].key);
    assert_eq!(end.activity, 1);
}

#[test]
fn an_end_is_asked_for_once_and_says_when_it_was_refused() {
    let mut window = leads();
    window.press(ActivityCommand::End(of_party(2)));
    window.press(ActivityCommand::End(of_party(2)));
    let (session, end) = window.asked_end();
    let refused = PluginDone::ActivityEnded(end, Err(denied()));
    window.done(session, refused);
    let said = ["Could not end Music. You are not allowed to do that."];
    assert_eq!(window.notices(), said);

    // It can be asked for again; that it was over by then is what was wanted.
    window.press(ActivityCommand::End(of_party(2)));
    let (session, end) = window.asked_end();
    let gone = RequestError::NotFound {
        message: String::new(),
    };
    window.done(session, PluginDone::ActivityEnded(end, Err(gone)));
    assert_eq!(window.notices().len(), 1);
}

#[test]
fn who_may_not_end_it_asks_for_nothing() {
    let mut window = leads();
    window.party(|party| forbid(party, Permissions::MANAGE_CHANNELS));
    window.press(ActivityCommand::End(of_party(1)));
    window.press(ActivityCommand::End(of_party(2)));
    window.press(ActivityCommand::End(of_party(77)));
    assert_eq!(question_of(&window), None);
    assert_eq!(window.asked, []);
}

#[test]
fn an_end_beyond_the_bound_is_not_asked_for() {
    let mut window = leads();
    let count = u64::try_from(MAX_ENDING_ACTIVITIES).unwrap() + 1;
    window.party(|party| {
        let all = (1..=count).map(|id| activity(id, MUSIC, LOBBY, JONAS));
        run(party, all.collect());
    });
    for id in 1..=count {
        window.press(ActivityCommand::End(of_party(id)));
    }
    assert_eq!(window.asked.len(), MAX_ENDING_ACTIVITIES);
    assert_eq!(window.notices().len(), 1);
}

/// To whoever is in its channel and to who started it, once, by name.
#[test]
fn another_member_who_ended_it_is_named() {
    let told = |channel: u64, starter: u64, by: u64| {
        let mut window = Window::open();
        let session = window.sources.sessions[0].key;
        let outcome = Outcome::ActivityEnded {
            session,
            activity: activity(1, POKER, channel, starter).into(),
            by,
        };
        let effects = settle(&mut window.view, &window.sources, outcome, NOW);
        window.finish(effects);
        window.notices()
    };
    let in_lobby = ["Jonas ended Poker. It stopped for everybody in Lobby."];
    assert_eq!(told(LOBBY, ME, JONAS), in_lobby);
    assert_eq!(told(LOBBY, JONAS, JONAS), in_lobby);
    let started = ["Jonas ended Poker. It stopped for everybody in Studio."];
    assert_eq!(told(STUDIO, ME, JONAS), started);
    assert_eq!(told(STUDIO, JONAS, JONAS), [""; 0]);
    assert_eq!(told(LOBBY, JONAS, ME), [""; 0], "the user knows");
}
