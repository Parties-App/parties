//! Connecting to a party of the list, and what the window does when the
//! party comes to the front by itself.

use super::*;
use crate::live::updates::UpdaterAsk;
use crate::model::Nickname;

#[test]
fn opening_a_party_without_a_session_connects_first() {
    let sources = sources(vec![(1, "Night Shift", None)]);
    let mut view = ViewState::new(true, "Mila");

    let effects = go(
        &mut view,
        &sources,
        Command::ShowView(View::Party(PartyId(1))),
    );
    assert_eq!(effects, [Effect::Connect { party: 1 }]);
    assert_eq!(view.view, View::Home, "the window waits where it is");
    assert!(view.connecting.contains(&1));
    // A second click does not start a second connect.
    assert!(
        go(
            &mut view,
            &sources,
            Command::ShowView(View::Party(PartyId(1)))
        )
        .is_empty()
    );
    // A party that is not in the list is nothing to connect to.
    assert!(
        go(
            &mut view,
            &sources,
            Command::ShowView(View::Party(PartyId(9)))
        )
        .is_empty()
    );

    // The session is there: the window enters.
    let more = settle(
        &mut view,
        &one_party(),
        Outcome::Connect {
            party: 1,
            result: Connected::Session { party: Some(1) },
        },
        NOW,
    );
    assert!(more.is_empty());
    assert_eq!(view.view, View::Party(PartyId(1)));
    assert_eq!(view.front, Some(1));
    assert!(view.connecting.is_empty());
}

#[test]
fn a_connect_that_fails_says_why_and_dims_the_party() {
    let sources = sources(vec![(1, "Night Shift", None)]);
    let mut view = ViewState::new(true, "Mila");
    go(&mut view, &sources, Command::RetryParty(PartyId(1)));
    assert!(view.connecting.contains(&1));

    settle(
        &mut view,
        &sources,
        Outcome::Connect {
            party: 1,
            result: Connected::Failed("Nothing answers at that address.".to_owned()),
        },
        NOW,
    );
    assert!(view.connecting.is_empty());
    assert!(view.unreachable.contains(&1));
    assert_eq!(
        texts(&view),
        [(
            "Could not connect to Night Shift. Nothing answers at that address.",
            ToastKind::Failed
        )]
    );
    assert_eq!(view.view, View::Home);
    // Trying again forgets the failure.
    assert_eq!(
        go(&mut view, &sources, Command::RetryParty(PartyId(1))),
        [Effect::Connect { party: 1 }]
    );
    assert!(view.unreachable.is_empty());
}

/// The window after the party that was being connected came to the front
/// over `question`.
fn after_the_connect(question: Prompt) -> ViewState {
    let mut view = ViewState::new(true, "Mila");
    let away = sources(vec![(1, "Night Shift", None)]);
    let asked = go(&mut view, &away, Command::ShowView(View::Party(PartyId(1))));
    assert_eq!(asked, [Effect::Connect { party: 1 }]);
    view.prompt = Some(question);
    let connected = Outcome::Connect {
        party: 1,
        result: Connected::Session { party: Some(1) },
    };
    settle(&mut view, &one_party(), connected, NOW);
    assert_eq!(view.front, Some(1));
    view
}

fn question(action: ConfirmAction) -> Prompt {
    confirm(action, String::new(), "", "")
}

#[test]
fn a_question_about_this_device_outlives_the_party_that_comes_to_the_front() {
    for (action, effect) in [
        (ConfirmAction::RemoveKey(3), Effect::RemoveKey { key: 3 }),
        (ConfirmAction::RemoveIdentity, Effect::RemoveIdentity),
        (
            ConfirmAction::RestartToUpdate,
            Effect::Updater(UpdaterAsk::Restart),
        ),
        (
            ConfirmAction::ForgetParty(PartyId(1)),
            Effect::ForgetParty {
                party: 1,
                session: Some(SessionKey(1)),
            },
        ),
    ] {
        let mut view = after_the_connect(question(action));
        assert_eq!(view.prompt, Some(question(action)));
        let asked = go(&mut view, &one_party(), Command::AcceptPrompt);
        assert_eq!(asked, [effect]);
        assert_eq!(view.prompt, None);
    }
}

#[test]
fn a_name_in_a_party_that_is_named_outlives_the_party_that_comes_to_the_front() {
    let own = Prompt::Nickname(Nickname {
        of: NicknameOf::Own {
            party: PartyId(2),
            party_name: "Day Shift".to_owned(),
        },
        name: "Milena".to_owned(),
    });
    assert_eq!(after_the_connect(own.clone()).prompt, Some(own));
}

#[test]
fn a_question_about_the_party_in_front_goes_with_it() {
    let of_a_member = Prompt::Nickname(Nickname {
        of: NicknameOf::Member {
            user: UserId(JONAS),
            current: "Jonas".to_owned(),
        },
        name: "Jonas".to_owned(),
    });
    let of_the_front = [
        of_a_member,
        question(ConfirmAction::Kick(UserId(JONAS))),
        question(ConfirmAction::LeaveParty),
        Prompt::CreateChannel(CreateChannel::new(true)),
    ];
    for prompt in of_the_front {
        assert_eq!(after_the_connect(prompt).prompt, None);
    }
}
