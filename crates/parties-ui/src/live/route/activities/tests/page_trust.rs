//! The question before the first page of a plugin.

use super::page::{MAKER, asking};
use super::party::give_page;
use super::*;
use crate::model::Dialog;

fn question(window: &Window) -> Option<(String, String)> {
    match window.state().prompt {
        Some(Prompt::Confirm(confirm)) => Some((confirm.title, confirm.body)),
        None => None,
        other => panic!("another question: {other:?}"),
    }
}

/// What the settings say yes to after the last save.
fn saved(window: &mut Window) -> Vec<(String, String)> {
    let effects = std::mem::take(&mut window.effects);
    let saved = effects.into_iter().rev().find_map(|effect| match effect {
        Effect::SaveSettings(settings) => Some(*settings),
        _ => None,
    });
    let Some(saved) = saved else {
        return Vec::new();
    };
    window.sources.client.settings = saved.clone();
    let trusted = saved.plugins.trusted().iter();
    trusted
        .map(|it| (it.plugin.clone(), it.publisher.clone()))
        .collect()
}

#[test]
fn it_asks_once_for_a_plugin_and_its_maker_and_nothing_runs_before() {
    let mut window = asking();
    window.open_page(1);
    let (title, body) = question(&window).expect("it asks");
    assert_eq!(title, "Open Poker in Night Shift?");
    let (about, added) = body.split_once('\n').expect("two parts");
    assert_eq!(
        about,
        "Poker was made by Example Games and comes from this party, not from Parties. It will \
         see your name, that you have its page open, and what you do on it."
    );
    assert_eq!(added, "You are asked once for each activity in a party.");
    assert_eq!((window.page(), window.wish()), (None, None));

    window.go(Command::AcceptPrompt);
    assert_eq!((question(&window), window.in_front()), (None, Some(1)));
    assert_eq!(saved(&mut window), [(POKER.to_owned(), MAKER.to_owned())]);

    // Not again, also not for another activity of it.
    window.press(ActivityCommand::Close(window.number()));
    window.party(|party| run(party, vec![activity(5, POKER, LOBBY, JONAS)]));
    window.open_page(5);
    assert_eq!((question(&window), window.in_front()), (None, Some(5)));
}

#[test]
fn no_is_no_and_is_asked_again() {
    let mut window = asking();
    window.open_page(1);
    window.go(Command::CancelPrompt);
    assert_eq!((question(&window), window.page()), (None, None));
    assert_eq!(saved(&mut window), []);
    window.finish(Vec::new());
    assert_eq!(question(&window), None);
    window.open_page(1);
    assert!(question(&window).is_some());
}

#[test]
fn another_maker_is_asked_about_anew() {
    let mut window = asking();
    window.open_page(1);
    window.go(Command::AcceptPrompt);
    saved(&mut window);
    // The party gives the plugin of another maker under the same name: what runs
    // is over, and is not opened by the old answer.
    window.party(|party| give_page(party, POKER, 1, "Somebody Else"));
    assert_eq!(window.wish(), None);
    let page = window.number();
    window.press(ActivityCommand::OpenAgain {
        page,
        anyway: false,
    });
    let (_, body) = question(&window).expect("it asks about the other");
    assert!(
        body.starts_with("Poker was made by Somebody Else"),
        "{body}"
    );
    assert_eq!(window.wish(), None);
}

/// What the user said yes to is the maker too, whatever else became of the
/// activity in the same turn.
#[test]
fn a_page_of_another_maker_runs_no_longer() {
    let others: [fn(&mut PartyData); 3] = [
        |_| {},
        |party| forbid(party, Permissions::USE_ACTIVITIES),
        |party| run(party, Vec::new()),
    ];
    for (at, other) in others.into_iter().enumerate() {
        let mut window = asking();
        window.open_page(1);
        window.go(Command::AcceptPrompt);
        assert!(window.wish().is_some(), "{at}");
        window.party(|party| {
            other(party);
            give_page(party, POKER, 1, "Somebody Else");
        });
        assert_eq!(window.wish(), None, "{at}");
    }
}

/// Also when the change and the answer come in one turn.
#[test]
fn the_question_goes_with_what_it_asks_about() {
    let changes: [fn(&mut PartyData); 5] = [
        |party| run(party, vec![activity(9, POKER, LOBBY, JONAS)]),
        |party| forbid(party, Permissions::USE_ACTIVITIES),
        |party| give_page(party, POKER, 1, "Somebody Else"),
        |party| people(party, &[(MY_SESSION, ME, STUDIO)]),
        |party| {
            std::sync::Arc::make_mut(&mut party.plugins.running).remove(POKER);
        },
    ];
    for (at, change) in changes.into_iter().enumerate() {
        let mut window = asking();
        window.open_page(1);
        window.party(change);
        assert_eq!(question(&window), None, "{at}");
        window.go(Command::AcceptPrompt);
        assert_eq!((window.page(), saved(&mut window)), (None, vec![]), "{at}");

        let mut window = asking();
        window.open_page(1);
        change(data(&mut window.sources));
        window.go(Command::AcceptPrompt);
        assert_eq!((window.page(), saved(&mut window)), (None, vec![]), "{at}");
    }
    let mut window = asking();
    window.open_page(1);
    window.sources.sessions.clear();
    window.finish(Vec::new());
    assert!(window.view.prompt.is_none());
}

/// Whatever is in front by then.
#[test]
fn the_answer_is_about_the_plugin_the_question_named() {
    let mut window = asking();
    let mut other = party_data("Old Guild");
    run(&mut other, vec![activity(1, POKER, LOBBY, JONAS)]);
    window.sources.sessions.push(session(9, 2, other));
    window.open_page(1);
    window.view.front = Some(2);
    window.view.view = View::Party(PartyId(2));
    window.finish(Vec::new());
    assert!(question(&window).is_some_and(|(title, _)| title == "Open Poker in Night Shift?"));
    window.go(Command::AcceptPrompt);
    let key = window.sources.sessions[0].key;
    assert!(window.wish().is_some_and(|wish| wish.session == key));
    assert_eq!(window.view.front, Some(1), "the page is there, and is seen");
}

#[test]
fn a_dialog_that_is_open_is_not_taken_away() {
    let mut window = asking();
    window.party(|party| run(party, Vec::new()));
    window.start(POKER);
    window.view.prompt = Some(Prompt::Confirm(Confirm::restart_in_a_call("2.1.0")));
    window.party(|party| run(party, vec![activity(7, POKER, LOBBY, ME)]));
    assert_eq!(window.state().dialog(), Some(Dialog::Prompt));
    assert!(question(&window).is_some_and(|(_, body)| !body.contains(MAKER)));
    window.go(Command::CancelPrompt);
    assert_eq!((question(&window), window.page()), (None, None));
}

/// Nothing stands behind a name in a manifest, whichever it is.
#[test]
fn a_plugin_that_says_it_is_ours_gets_no_better_sentence() {
    let mut window = asking();
    window.party(|party| give_page(party, POKER, 1, "Parties"));
    window.open_page(1);
    let (_, body) = question(&window).expect("it asks");
    let foreign = "Poker was made by Parties and comes from this party, not from Parties.";
    assert!(body.starts_with(foreign), "{body}");
}
