//! The touch of a hardware key that a party lacks: what is asked for, what
//! the card and the row of the key say meanwhile, and what comes of an answer.

use parties_core::RequestError;
use parties_core::key_touch::TouchKey;

use super::super::authenticator::{
    AuthenticatorError, FakeAuthenticator, KeyFailure, ScriptedAuthenticator,
};
use super::super::effect::{
    Effect, KeyAsk, KeyOutcome, KeyRequestId, LinkAnswer, NotLinked, Outcome,
};
use super::super::project::project;
use super::super::source::{Sources, StoredKey};
use super::super::testing::{NOW, asks, came, party_data, sources};
use super::super::view::{KeyRequests, ViewState};
use super::{pages_upkeep, route, settle};
use crate::commands::Command;
use crate::model::{
    KeyAsker, KeyDialog, KeyFault, KeyKind, KeyRequest, KeyStep, KeyTouch, MissingKey, PartyId,
    ShellState, TouchPhase, View,
};

/// The parties, of which the last one is not connected.
const NIGHT_SHIFT: u64 = 1;
const RAIDERS: u64 = 2;
const ATTIC: u64 = 3;
/// The keys, the one that was added first at the front.
const DESK: u32 = 2;
const SPARE: u32 = 3;

const ASKERS: [KeyAsker; 2] = [KeyAsker::System, KeyAsker::Window];
const TOUCH: KeyStep = KeyStep::Touch { second: false };

/// The window on Night Shift, with keys that every party lacks and whose
/// secrets are not at hand.
fn window(asker: KeyAsker, keys: &[u32]) -> (ViewState, Sources) {
    let mut sources = sources(vec![
        (NIGHT_SHIFT, "Night Shift", Some(party_data("Night Shift"))),
        (RAIDERS, "Raiders", Some(party_data("Raiders"))),
        (ATTIC, "Attic", None),
    ]);
    let identity = sources.client.identity.as_mut().expect("an identity");
    for key in keys {
        identity.keys.push(StoredKey {
            id: *key,
            kind: KeyKind::HardwareKey,
            label: format!("Key {key}"),
            added_at_ms: NOW,
            last_used_at_ms: None,
        });
        identity.touch_keys.push(TouchKey {
            key: *key,
            at_hand: false,
            lacking: vec![NIGHT_SHIFT, RAIDERS, ATTIC],
        });
    }
    let mut view = ViewState::new(true, "Mila");
    let key = FakeAuthenticator::new();
    view.keys = match asker {
        KeyAsker::System => KeyRequests::of(Some(&key)),
        KeyAsker::Window => KeyRequests::of(Some(&ScriptedAuthenticator::new(key))),
    };
    view.view = View::Party(PartyId(NIGHT_SHIFT));
    (view, sources)
}

fn go(view: &mut ViewState, sources: &Sources, command: Command) -> Vec<Effect> {
    route(view, sources, command, NOW)
}

fn drawn(view: &ViewState, sources: &Sources) -> ShellState {
    project(sources, view, NOW)
}

fn card(view: &ViewState, sources: &Sources) -> Option<KeyRequest> {
    drawn(view, sources).key_request
}

fn row(view: &ViewState, sources: &Sources, key: u32) -> Option<MissingKey> {
    let keys = drawn(view, sources).keys.keys;
    let row = keys.into_iter().find(|row| row.id == key);
    row.expect("the row of the key").missing
}

fn notices(view: &ViewState) -> Vec<&str> {
    let texts = view.toasts.iter().map(|entry| entry.toast.text.as_str());
    texts.collect()
}

/// Presses "Link key" of `key`, and has the key asked for its touch. Returns
/// the request.
fn link(view: &mut ViewState, sources: &Sources, key: u32) -> KeyRequestId {
    let effects = go(view, sources, Command::LinkKey(key));
    assert_eq!(effects, asks(view, KeyAsk::Link { key }));
    view.keys.request().expect("the key is asked for")
}

/// The touches of the card and of the row, which are the same.
fn touch(view: &ViewState, sources: &Sources) -> KeyTouch {
    let on_card = card(view, sources).expect("the card").touch;
    let in_row = row(view, sources, DESK).expect("the line of the row").touch;
    assert_eq!(on_card, in_row);
    on_card
}

const fn answer(party: u64, came: Result<(), NotLinked>) -> LinkAnswer {
    LinkAnswer {
        key: DESK,
        party,
        came,
    }
}

fn refused() -> NotLinked {
    NotLinked::Failed(RequestError::LimitExceeded {
        message: String::new(),
    })
}

/// The key of the test was touched and the parties answered: those that took
/// it do not lack it any more, and its secret is at hand.
fn linked(view: &mut ViewState, sources: &mut Sources, answers: Vec<LinkAnswer>) {
    let identity = sources.client.identity.as_mut().expect("an identity");
    let key = &mut identity.touch_keys[0];
    key.at_hand = true;
    key.lacking.retain(|party| {
        let took = |answer: &LinkAnswer| answer.party == *party && answer.came.is_ok();
        !answers.iter().any(took)
    });
    came(view, sources, KeyOutcome::Linked(answers));
    pages_upkeep(view, sources);
}

#[test]
fn nothing_is_asked_of_the_key_before_the_press() {
    for asker in ASKERS {
        let (view, sources) = window(asker, &[DESK]);
        let card = card(&view, &sources).expect("the card");
        assert_eq!((card.key, card.party.as_str()), (DESK, "Night Shift"));
        assert_eq!(card.more, ["Raiders"]);
        assert_eq!(card.touch, KeyTouch::READY);
        let row = row(&view, &sources, DESK).expect("a line");
        assert_eq!(row.connected, ["Night Shift", "Raiders"]);
        assert_eq!(row.offline, ["Attic"]);
        assert_eq!(view.keys.request(), None);
    }
}

/// Our "Cancel" leaves the card and the row as they were before the press, and
/// nothing is said: whoever asks, on the first try and after one that came to
/// nothing.
#[test]
fn a_cancel_leaves_everything_as_it_was() {
    for asker in ASKERS {
        let (mut view, sources) = window(asker, &[DESK]);
        for failed_before in [false, true] {
            if failed_before {
                link(&mut view, &sources, DESK);
                came(
                    &mut view,
                    &sources,
                    KeyOutcome::Failed(KeyFailure::Asked(AuthenticatorError::Cancelled)),
                );
            }
            let before = drawn(&view, &sources);
            assert_eq!(touch(&view, &sources).failed, failed_before);
            let request = link(&mut view, &sources, DESK);
            assert_eq!(touch(&view, &sources).phase, TouchPhase::Asked(asker));
            let effects = go(&mut view, &sources, Command::KeyDialogCancel);
            assert_eq!(effects, [Effect::CancelKey { request }]);
            assert_eq!(drawn(&view, &sources), before, "{asker:?} {failed_before}");
            // What the system still says of it changes nothing.
            let came = KeyOutcome::Failed(KeyFailure::Asked(AuthenticatorError::Cancelled));
            settle(&mut view, &sources, Outcome::Key { request, came }, NOW);
            assert_eq!(drawn(&view, &sources), before, "{asker:?} {failed_before}");
            assert!(notices(&view).is_empty());
        }
    }
}

/// While the system asks, this window opens no dialog; where the window asks,
/// it does, and its first step says what for.
#[test]
fn only_a_window_that_asks_itself_opens_a_dialog() {
    let (mut view, sources) = window(KeyAsker::System, &[DESK]);
    link(&mut view, &sources, DESK);
    assert_eq!(view.key_dialog, None);

    let (mut view, sources) = window(KeyAsker::Window, &[DESK]);
    link(&mut view, &sources, DESK);
    let step = KeyStep::PlugIn { taken_out: false };
    came(&mut view, &sources, KeyOutcome::Step(step));
    let Some(KeyDialog::Waiting(wait)) = &view.key_dialog else {
        panic!("no wait: {:?}", view.key_dialog);
    };
    assert_eq!(wait.note, "It links your key to Night Shift and Raiders.");
}

/// What the system ends is a try that came to nothing, also where it says why:
/// the card shows it, and nothing else does.
#[test]
fn what_the_system_ends_is_a_failed_try_on_the_card() {
    let failures = [
        AuthenticatorError::Cancelled,
        AuthenticatorError::NoCredential,
        AuthenticatorError::Timeout,
    ];
    for error in failures {
        let (mut view, sources) = window(KeyAsker::System, &[DESK]);
        link(&mut view, &sources, DESK);
        let failure = KeyOutcome::Failed(KeyFailure::Asked(error));
        came(&mut view, &sources, failure);
        let failed = KeyTouch {
            failed: true,
            ..KeyTouch::READY
        };
        assert_eq!(touch(&view, &sources), failed, "{error:?}");
        assert_eq!((view.key_dialog.clone(), notices(&view)), (None, vec![]));
        // It can be tried again.
        link(&mut view, &sources, DESK);
    }
}

/// Where this window asks, the dialog says what went wrong, and "Try again"
/// there asks for the same key. Closed, the card has it.
#[test]
fn what_went_wrong_in_the_dialog_is_on_the_card_behind_it() {
    let (mut view, sources) = window(KeyAsker::Window, &[DESK]);
    link(&mut view, &sources, DESK);
    let failure = KeyOutcome::Failed(KeyFailure::WrongKey);
    came(&mut view, &sources, failure);
    let Some(KeyDialog::Problem(problem)) = &view.key_dialog else {
        panic!("no problem: {:?}", view.key_dialog);
    };
    assert_eq!(problem.fault, KeyFault::WrongKey);
    assert!(touch(&view, &sources).failed);
    let effects = go(&mut view, &sources, Command::KeyDialogAccept);
    assert_eq!(effects, asks(&view, KeyAsk::Link { key: DESK }));
    came(
        &mut view,
        &sources,
        KeyOutcome::Failed(KeyFailure::WrongKey),
    );
    go(&mut view, &sources, Command::KeyDialogCancel);
    assert_eq!(view.key_dialog, None);
    assert!(touch(&view, &sources).failed);
    assert!(notices(&view).is_empty());
}

/// The key was touched, and this device could not keep its secret for the run:
/// a notice says so. "Plug in and touch" would be wrong, so the card and the
/// row are as before the press, on the first try and after one that came to
/// nothing.
#[test]
fn a_key_that_could_not_be_kept_is_no_failed_try() {
    for asker in ASKERS {
        let (mut view, sources) = window(asker, &[DESK]);
        for failed_before in [false, true] {
            if failed_before {
                link(&mut view, &sources, DESK);
                let failure = KeyOutcome::Failed(KeyFailure::Asked(AuthenticatorError::Cancelled));
                came(&mut view, &sources, failure);
            }
            let before = (card(&view, &sources), row(&view, &sources, DESK));
            assert_eq!(touch(&view, &sources).failed, failed_before);
            link(&mut view, &sources, DESK);
            let failure = KeyFailure::NotKept("The keystore refused.".to_owned());
            came(&mut view, &sources, KeyOutcome::Failed(failure));
            assert_eq!(notices(&view), ["The keystore refused."], "{asker:?}");
            assert_eq!(view.key_dialog, None);
            let after = (card(&view, &sources), row(&view, &sources, DESK));
            assert_eq!(after, before, "{asker:?} {failed_before}");
            view.toasts.clear();
        }
    }
}

#[test]
fn the_key_is_asked_for_once() {
    let (mut view, sources) = window(KeyAsker::System, &[DESK, SPARE]);
    let request = link(&mut view, &sources, DESK);
    for key in [DESK, SPARE] {
        let again = go(&mut view, &sources, Command::LinkKey(key));
        assert_eq!(again, [], "{key}");
    }
    assert_eq!(view.keys.request(), Some(request));
    // The other key waits, and this one is not removed meanwhile.
    let other = row(&view, &sources, SPARE).expect("a line");
    assert_eq!(other.touch.phase, TouchPhase::Waits);
    go(&mut view, &sources, Command::RemoveKey(DESK));
    assert_eq!(view.prompt, None);
}

#[test]
fn a_key_that_no_party_lacks_or_nobody_knows_is_not_asked_for() {
    let (mut view, mut sources) = window(KeyAsker::System, &[DESK]);
    assert_eq!(go(&mut view, &sources, Command::LinkKey(9)), []);
    let identity = sources.client.identity.as_mut().expect("an identity");
    // Only the party that is not connected lacks it.
    identity.touch_keys[0].lacking = vec![ATTIC];
    assert_eq!(go(&mut view, &sources, Command::LinkKey(DESK)), []);
    assert_eq!(card(&view, &sources), None);
    let row = row(&view, &sources, DESK).expect("a line");
    assert!(!row.has_button());
}

/// "Later" holds in every party and for every key, also after the connection
/// was lost. The Keys page offers the key still, and a failed try from there
/// does not bring the card back.
#[test]
fn later_puts_off_both_keys_in_every_party() {
    let (mut view, mut sources) = window(KeyAsker::System, &[DESK, SPARE]);
    assert!(card(&view, &sources).is_some_and(|card| card.several_keys));
    assert_eq!(go(&mut view, &sources, Command::PutOffKeyLink), []);
    assert_eq!(card(&view, &sources), None);
    view.view = View::Party(PartyId(RAIDERS));
    assert_eq!(card(&view, &sources), None);
    // It connects again, and the silent linking of that is over.
    let session = sources.sessions.remove(0);
    pages_upkeep(&mut view, &sources);
    sources.sessions.insert(0, session);
    let silently = Outcome::LinkedSilently {
        connected: Some(NIGHT_SHIFT),
        answers: Vec::new(),
    };
    settle(&mut view, &sources, silently, NOW);
    view.view = View::Party(PartyId(NIGHT_SHIFT));
    assert_eq!(card(&view, &sources), None);

    link(&mut view, &sources, DESK);
    let failure = KeyOutcome::Failed(KeyFailure::Asked(AuthenticatorError::Cancelled));
    came(&mut view, &sources, failure);
    assert!(row(&view, &sources, DESK).is_some_and(|row| row.touch.failed));
    assert_eq!(card(&view, &sources), None);
}

#[test]
fn a_party_is_asked_for_after_its_silent_linking() {
    let (mut view, sources) = window(KeyAsker::System, &[DESK]);
    view.keys.touches.linking_began(NIGHT_SHIFT);
    assert_eq!(card(&view, &sources), None);
    // An effect that found no room is over as well: nobody will say so.
    let session = sources.sessions[0].key;
    view.not_asked(&[Effect::LinkKeys {
        session,
        connected: Some(NIGHT_SHIFT),
    }]);
    assert!(card(&view, &sources).is_some());
}

#[test]
fn what_the_parties_said_is_said_once() {
    let (mut view, mut sources) = window(KeyAsker::System, &[DESK]);
    link(&mut view, &sources, DESK);
    let answers = vec![answer(NIGHT_SHIFT, Ok(())), answer(RAIDERS, Err(refused()))];
    linked(&mut view, &mut sources, answers);
    let said = notices(&view);
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(
        said[0],
        "\u{201c}Key 2\u{201d} is linked to Night Shift. Attic is offline and links next time."
    );
    assert!(said[1].starts_with("Could not link the key to Raiders."));
    assert_eq!(card(&view, &sources), None);
    // The party that refused is not asked for again by the card; the row
    // offers it.
    view.view = View::Party(PartyId(RAIDERS));
    assert_eq!(card(&view, &sources), None);
    let row = row(&view, &sources, DESK).expect("a line");
    assert_eq!(row.connected, ["Raiders"]);
}

/// The connection broke after the touch: nobody refused anything, and the key
/// is linked with the next one.
#[test]
fn nothing_is_said_of_a_party_that_was_lost() {
    let (mut view, mut sources) = window(KeyAsker::System, &[DESK]);
    link(&mut view, &sources, DESK);
    sources.sessions.clear();
    let lost = [NIGHT_SHIFT, RAIDERS].map(|party| answer(party, Err(NotLinked::Lost)));
    linked(&mut view, &mut sources, lost.to_vec());
    assert!(notices(&view).is_empty());
    assert_eq!(card(&view, &sources), None);
}

/// A party left the list while another was still asked. It has no name any
/// more, so neither what it took nor what it refused is said.
#[test]
fn nothing_is_said_of_a_party_that_left_the_list() {
    let said_after = |left: &[u64], answers: Vec<LinkAnswer>| {
        let (mut view, mut sources) = window(KeyAsker::System, &[DESK]);
        link(&mut view, &sources, DESK);
        let is_left = |party: u64| left.contains(&party);
        sources.client.parties.retain(|party| !is_left(party.id));
        sources
            .sessions
            .retain(|session| !session.party.is_some_and(is_left));
        let identity = sources.client.identity.as_mut().expect("an identity");
        identity.touch_keys[0]
            .lacking
            .retain(|party| !is_left(*party));
        linked(&mut view, &mut sources, answers);
        notices(&view)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let took = |party| answer(party, Ok(()));
    let refuses = |party| answer(party, Err(refused()));
    assert_eq!(
        said_after(
            &[NIGHT_SHIFT, ATTIC],
            vec![took(NIGHT_SHIFT), took(RAIDERS)]
        ),
        ["\u{201c}Key 2\u{201d} is linked to Raiders."]
    );
    assert_eq!(
        said_after(
            &[NIGHT_SHIFT, ATTIC],
            vec![refuses(NIGHT_SHIFT), took(RAIDERS)]
        ),
        ["\u{201c}Key 2\u{201d} is linked to Raiders."]
    );
    // Nobody is left to speak of.
    let everyone = [NIGHT_SHIFT, RAIDERS];
    let answers = vec![took(NIGHT_SHIFT), refuses(RAIDERS)];
    assert!(said_after(&everyone, answers).is_empty());
}

/// The key was touched while the user pressed "Cancel": there is nothing to
/// end any more.
#[test]
fn a_cancel_after_the_touch_changes_nothing() {
    for asker in ASKERS {
        cancel_after_the_touch(asker);
    }
}

fn cancel_after_the_touch(asker: KeyAsker) {
    let (mut view, sources) = window(asker, &[DESK]);
    let request = link(&mut view, &sources, DESK);
    came(&mut view, &sources, KeyOutcome::Step(TOUCH));
    assert_eq!(view.key_dialog.is_some(), asker == KeyAsker::Window);
    assert!(view.keep_key_answer(request));
    let answered = TouchPhase::Answered(asker);
    assert_eq!(touch(&view, &sources).phase, answered);
    assert_eq!(go(&mut view, &sources, Command::KeyDialogCancel), []);
    assert_eq!(touch(&view, &sources).phase, answered);
    // The dialog of the window has closed, and a step that was on its way
    // does not open it again.
    came(&mut view, &sources, KeyOutcome::Step(TOUCH));
    assert_eq!(view.key_dialog, None);
}

#[test]
fn a_client_without_hardware_keys_shows_nothing_of_it() {
    let (mut view, sources) = window(KeyAsker::System, &[DESK]);
    view.keys.offer.hardware_keys = false;
    assert_eq!(card(&view, &sources), None);
    assert_eq!(row(&view, &sources, DESK), None);
    assert_eq!(go(&mut view, &sources, Command::LinkKey(DESK)), []);
}
