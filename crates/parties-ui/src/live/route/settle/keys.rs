//! What a passkey or a hardware key did, or did not do.

use super::super::super::authenticator::KeyFailure;
use super::super::super::effect::{Effect, KeyOutcome, KeyRequestId, LinkAnswer, NotLinked};
use super::super::super::source::Sources;
use super::super::super::text;
use super::super::super::view::{UnderWay, ViewState, connected_parties};
use crate::l10n::sentences;
use crate::model::{
    BackupPhrase, HardwareKeyName, KeyAsker, KeyDialog, KeyFault, KeyKind, KeyProblem, KeyTask,
    Onboarding, PartyLinkLine, View, in_a_sentence,
};
use crate::msg;

/// Something came of `request`, or it is a step further. When it is not
/// the request under way it is over: the user ended it while this was on
/// its way, and what the window shows since is about something else.
pub(super) fn key_came(
    view: &mut ViewState,
    sources: &Sources,
    request: KeyRequestId,
    came: KeyOutcome,
    now_ms: i64,
) {
    if view.keys.request() != Some(request) {
        return;
    }
    if let KeyOutcome::Step(step) = came {
        view.key_step(step, now_ms);
        return;
    }
    let Some(over) = view.end_key_request() else {
        return;
    };
    match came {
        KeyOutcome::Step(_) => {}
        // A key in a passkey has a recovery phrase as a key on this device
        // has (doc 13, 7.2): the passkey just gave it, and it is written
        // down before the identity is used.
        KeyOutcome::Created { words: Some(words) } => {
            take_name(view, sources);
            view.onboarding = Some(Onboarding::Backup(BackupPhrase {
                words,
                written: false,
                in_passkey: true,
            }));
        }
        KeyOutcome::Created { words: None } | KeyOutcome::Restored => {
            identity_in_use(view, sources);
        }
        KeyOutcome::Added { key, links } => key_added(view, over.kind, key, links),
        KeyOutcome::Words(words) => view.key_dialog = Some(KeyDialog::RecoveryPhrase(words)),
        KeyOutcome::Linked(answers) => key_linked(view, sources, over, &answers, now_ms),
        KeyOutcome::Failed(failure) => key_failed(view, over, failure, now_ms),
    }
}

/// Ends the request to a key that is under way, whose answer nobody would
/// use any more.
pub(super) fn nothing_to_ask_for(view: &mut ViewState) -> Vec<Effect> {
    let asked = view.end_key_request();
    let ended = asked.map(|asked| Effect::CancelKey { request: asked.id });
    ended.into_iter().collect()
}

/// The keys at hand were linked without a touch: `connected` may ask for one
/// from now on, if it lacks a key still.
pub(super) fn linked_silently(
    view: &mut ViewState,
    connected: Option<u64>,
    answers: &[LinkAnswer],
) {
    remember(view, answers);
    if let Some(party) = connected {
        view.keys.touches.linking_ended(party);
    }
}

fn remember(view: &mut ViewState, answers: &[LinkAnswer]) {
    let touches = &mut view.keys.touches;
    for answer in answers {
        touches.answered(answer.key, answer.party, answer.counts_as());
    }
}

/// The key was touched: which parties took it, which of them did not, and
/// which get it later. Of a party whose connection is gone nothing is said:
/// the key is at hand now, and it is asked again as it connects. Nor of one
/// that left the list while others were still asked: it has no name any more.
fn key_linked(
    view: &mut ViewState,
    sources: &Sources,
    over: UnderWay,
    answers: &[LinkAnswer],
    now_ms: i64,
) {
    let KeyTask::Link(key) = over.task else {
        return;
    };
    view.keys.touches.touched(key);
    remember(view, answers);
    let of_the_list = || {
        let is_known = |answer: &&LinkAnswer| sources.party(answer.party).is_some();
        answers.iter().filter(is_known)
    };
    let took: Vec<_> = of_the_list()
        .filter(|answer| answer.came.is_ok())
        .map(|answer| sources.party_name(answer.party))
        .collect();
    let label = sources
        .client
        .identity
        .iter()
        .flat_map(|identity| &identity.keys)
        .find(|stored| stored.id == key)
        .map_or("", |stored| &stored.label);
    if !took.is_empty() {
        let linked = msg::key_touch_linked(label, &in_a_sentence(&took));
        let connected = connected_parties(sources);
        let facts = view.keys.facts(sources, &connected);
        let offline = view.keys.touches.missing(&facts, key).offline;
        view.done(
            match offline[..] {
                [] => linked,
                [party] => {
                    let later = msg::key_touch_linked_later(&sources.party_name(party));
                    sentences(&linked, &later)
                }
                [..] => {
                    let count = u64::try_from(offline.len()).unwrap_or(u64::MAX);
                    sentences(&linked, &msg::key_touch_linked_later_many(count))
                }
            },
            now_ms,
        );
    }
    for answer in of_the_list() {
        if let Err(NotLinked::Failed(error)) = &answer.came {
            let failed = msg::failed_link_key(&sources.party_name(answer.party));
            view.failed(text::refused(&failed, error), now_ms);
        }
    }
}

/// The name of the account, as it was stored with the identity.
fn take_name(view: &mut ViewState, sources: &Sources) {
    view.display_name
        .clone_from(&sources.client.settings.account.display_name);
}

/// The identity of this device is there: the window opens on Home.
pub(super) fn identity_in_use(view: &mut ViewState, sources: &Sources) {
    take_name(view, sources);
    view.onboarding = None;
    view.view = View::Home;
}

/// A key was not of use: the dialog that says why, or a notice where there
/// is nothing to try. A key that was to be linked says it where it was asked
/// for, and in the dialog only where this window asked.
///
/// A key that was touched and could not be kept is no failed try of a link:
/// the advice for one, to touch the key, would be wrong.
fn key_failed(view: &mut ViewState, over: UnderWay, failure: KeyFailure, now_ms: i64) {
    let was_touched = matches!(failure, KeyFailure::NotKept(_));
    let links = if let KeyTask::Link(key) = over.task {
        if !was_touched {
            view.keys.touches.failed(key);
        }
        true
    } else {
        false
    };
    let fault = match failure {
        KeyFailure::Asked(error) => match error.fault() {
            Some(fault) => fault,
            // The user closed the system's dialog.
            None => {
                if let Some(text) = over.task.cancelled() {
                    view.failed(text, now_ms);
                }
                return;
            }
        },
        KeyFailure::WrongKey => KeyFault::WrongKey,
        KeyFailure::NotKept(text) => {
            view.failed(text, now_ms);
            return;
        }
    };
    if links && view.keys.asker == KeyAsker::System {
        return;
    }
    let problem = KeyProblem::new(fault, over.kind, over.task).asked_by(view.keys.asker);
    view.key_dialog = Some(KeyDialog::Problem(problem));
}

/// One more key of the identity is stored.
fn key_added(view: &mut ViewState, kind: KeyKind, key: u32, links: Vec<PartyLinkLine>) {
    view.key_dialog = Some(match kind {
        KeyKind::Passkey => {
            view.keys.linking = Some(key);
            KeyDialog::PasskeyLinked(links)
        }
        // The key is stored under a name of its kind; its last step asks
        // for the user's own.
        KeyKind::HardwareKey => {
            view.key_named = Some(key);
            KeyDialog::NameHardwareKey(HardwareKeyName {
                name: String::new(),
            })
        }
    });
}

/// A party took a key that was added, or did not: "Passkey added" says so,
/// while it is open for that key.
pub(super) fn key_links(view: &mut ViewState, key: u32, links: Vec<PartyLinkLine>) {
    if view.keys.linking != Some(key) {
        return;
    }
    if let Some(KeyDialog::PasskeyLinked(shown)) = &mut view.key_dialog {
        *shown = links;
    }
}

/// A key is removed, or stays for a reason.
pub(super) fn key_removed(
    view: &mut ViewState,
    key: u32,
    removed: Result<(), String>,
    now_ms: i64,
) {
    view.keys.removing.retain(|removing| *removing != key);
    match removed {
        Ok(()) => view.done(msg::key_removed(), now_ms),
        Err(text) => view.failed(text, now_ms),
    }
}
