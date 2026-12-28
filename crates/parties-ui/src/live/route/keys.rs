//! The keys of the identity that are not on this device: asking for a
//! passkey or a hardware key, the dialogs around it, and the rows of
//! "Your keys".

use parties_core::key_touch::Asking;

use super::super::effect::{Effect, KeyAsk};
use super::super::source::Sources;
use super::super::view::{ViewState, connected_parties};
use crate::commands::Command;
use crate::model::{
    Confirm, KeyAsker, KeyDialog, KeyHome, KeyKind, KeyReply, KeyTask, Onboarding, Prompt,
    RestoreMethod, WaitInstead, in_a_sentence,
};

/// Carries out a command about the keys of the user.
pub(super) fn route(
    view: &mut ViewState,
    sources: &Sources,
    command: &Command,
    now_ms: i64,
) -> Vec<Effect> {
    match *command {
        Command::AddPasskey => introduce_passkey(view, sources),
        Command::AddHardwareKey => return add_hardware_key(view, sources, now_ms),
        Command::LinkKey(key) => return link_key(view, sources, key, now_ms),
        Command::PutOffKeyLink => view.keys.touches.put_off(),
        Command::KeyDialogAccept => return accept_key_dialog(view, sources, now_ms),
        Command::KeyDialogAlternative => return key_dialog_alternative(view, now_ms),
        Command::KeyDialogCancel => return cancel_key(view, now_ms),
        Command::RemoveKey(key) => ask_remove_key(view, sources, key),
        Command::SetPinShown(shown) => {
            if let Some(dialog) = &mut view.key_dialog {
                dialog.show_pin(shown);
            }
        }
        _ => {}
    }
    Vec::new()
}

/// What is remembered of the touches of a key follows the keys on record.
pub(super) fn upkeep(view: &mut ViewState, sources: &Sources) {
    let keys = sources.client.identity.as_ref();
    let keys = keys.map_or(&[][..], |identity| &identity.touch_keys);
    view.keys.touches.follow(keys);
}

/// Asks for a passkey or a hardware key: opens the dialog that waits for
/// it, and starts the request. Every request to a key starts here, and
/// "Try again" starts the same one again.
///
/// One request at a time: a key is asked by one, and a second would wait
/// behind it unseen.
pub(super) fn ask_key(
    view: &mut ViewState,
    kind: KeyKind,
    task: KeyTask,
    now_ms: i64,
) -> Vec<Effect> {
    if view.asks_a_key() {
        return Vec::new();
    }
    let ask = match task {
        KeyTask::Create => {
            let Some(Onboarding::Create(create)) = &view.onboarding else {
                return Vec::new();
            };
            let name = create.name.trim().to_owned();
            if name.is_empty() {
                return Vec::new();
            }
            KeyAsk::Create { name, kind }
        }
        KeyTask::Restore | KeyTask::Unlock => {
            // Both belong to the step that brings a key back.
            let Some(Onboarding::Restore(restore)) = &view.onboarding else {
                return Vec::new();
            };
            if restore.missing.is_some() {
                KeyAsk::Unlock { kind }
            } else {
                KeyAsk::Restore { kind }
            }
        }
        KeyTask::Add => {
            // A key is added to an identity that is there and in use.
            if view.onboarding.is_some() {
                return Vec::new();
            }
            KeyAsk::Add { kind }
        }
        KeyTask::Reveal => {
            if view.onboarding.is_some() {
                return Vec::new();
            }
            KeyAsk::Reveal
        }
        KeyTask::Link(key) => KeyAsk::Link { key },
    };
    let request = view.begin_key_request(kind, task, now_ms);
    vec![Effect::AskKey { request, ask }]
}

/// The user's answer to the key that is being asked.
fn answer_key(view: &ViewState, reply: KeyReply) -> Vec<Effect> {
    let request = view.keys.request();
    request
        .map(|request| Effect::AnswerKey { request, reply })
        .into_iter()
        .collect()
}

/// "Add a passkey": what one is, before the system is asked for it.
fn introduce_passkey(view: &mut ViewState, sources: &Sources) {
    if sources.client.identity.is_some() && !view.asks_a_key() {
        view.key_dialog = Some(KeyDialog::PasskeyIntro);
    }
}

/// "Add a hardware key".
fn add_hardware_key(view: &mut ViewState, sources: &Sources, now_ms: i64) -> Vec<Effect> {
    if sources.client.identity.is_none() {
        return Vec::new();
    }
    ask_key(view, KeyKind::HardwareKey, KeyTask::Add, now_ms)
}

/// "Link key": one touch of a hardware key that a party lacks, for every
/// connected party that does. Whether it may be asked for is the rule of
/// [`KeyTouches`](parties_core::key_touch::KeyTouches).
fn link_key(view: &mut ViewState, sources: &Sources, key: u32, now_ms: i64) -> Vec<Effect> {
    let connected = connected_parties(sources);
    let facts = view.keys.facts(sources, &connected);
    if view.onboarding.is_some() || !view.keys.touches.may_ask(&facts, key) {
        return Vec::new();
    }
    let parties = view.keys.touches.missing(&facts, key).connected;
    let parties: Vec<_> = parties
        .into_iter()
        .map(|party| sources.party_name(party))
        .collect();
    view.keys.links_to = in_a_sentence(&parties);
    ask_key(view, KeyKind::HardwareKey, KeyTask::Link(key), now_ms)
}

/// "Try again", "Create passkey", "Continue", "Set PIN", "Add key",
/// "Done": the button of the dialog about a key that goes on.
fn accept_key_dialog(view: &mut ViewState, sources: &Sources, now_ms: i64) -> Vec<Effect> {
    let typed = view.keys.typed.take();
    match view.key_dialog.take() {
        Some(KeyDialog::PasskeyIntro) if sources.client.identity.is_some() => {
            ask_key(view, KeyKind::Passkey, KeyTask::Add, now_ms)
        }
        // "Try again" and "Use another key" ask for the same thing again.
        Some(KeyDialog::Problem(problem)) => match problem.task {
            KeyTask::Link(key) => link_key(view, sources, key, now_ms),
            task => ask_key(view, problem.kind, task, now_ms),
        },
        // The key is stored already; this gives it its name.
        Some(KeyDialog::NameHardwareKey(name)) => {
            let typed = name.name.trim().to_owned();
            match view.key_named {
                Some(_) if typed.is_empty() => {
                    view.key_dialog = Some(KeyDialog::NameHardwareKey(name));
                    Vec::new()
                }
                Some(key) => {
                    view.key_named = None;
                    vec![Effect::NameKey { key, name: typed }]
                }
                None => Vec::new(),
            }
        }
        // The PIN goes to the key, and the dialog waits for its word.
        Some(mut asks @ (KeyDialog::Pin(_) | KeyDialog::SetPin(_))) => {
            let reply = typed.and_then(|typed| asks.answer(typed));
            view.key_dialog = Some(asks);
            reply.map_or_else(Vec::new, |reply| answer_key(view, reply))
        }
        // The key or the system is waited for: there is nothing to accept.
        Some(waiting @ (KeyDialog::Waiting(_) | KeyDialog::Replug(_))) => {
            view.key_dialog = Some(waiting);
            Vec::new()
        }
        // "Done": the words are gone with the dialog.
        Some(
            KeyDialog::RecoveryPhrase(_) | KeyDialog::PasskeyLinked(_) | KeyDialog::PasskeyIntro,
        )
        | None => Vec::new(),
    }
}

/// The other button of a dialog about a key: the way around what went
/// wrong, or something else than what is waited for.
fn key_dialog_alternative(view: &mut ViewState, now_ms: i64) -> Vec<Effect> {
    match &view.key_dialog {
        // The wait goes on until the key asks for the PIN.
        Some(KeyDialog::Waiting(wait)) if wait.instead == Some(WaitInstead::Pin) => {
            return answer_key(view, KeyReply::UsePin);
        }
        Some(KeyDialog::Pin(_) | KeyDialog::SetPin(_) | KeyDialog::Replug(_)) => {
            return Vec::new();
        }
        // Leaving the wait any other way than by its end is a cancel.
        Some(KeyDialog::Waiting(_)) => return cancel_key(view, now_ms),
        _ => {}
    }
    if let Some(KeyDialog::Problem(problem)) = view.key_dialog.take() {
        match (&mut view.onboarding, problem.task) {
            // "Keep it on this device".
            (Some(Onboarding::Create(create)), KeyTask::Create) => {
                create.home = KeyHome::Device;
            }
            // "Use recovery phrase instead", where the step takes one.
            (Some(Onboarding::Restore(restore)), KeyTask::Restore | KeyTask::Unlock)
                if restore.methods().contains(&RestoreMethod::Phrase) =>
            {
                restore.method = RestoreMethod::Phrase;
                restore.error = None;
            }
            // "Close".
            _ => {}
        }
    }
    Vec::new()
}

/// Closes the dialog about a key, and ends the request where one is under
/// way: at every step of it, and also before its first.
///
/// Of a request the window asked for a notice says what was not done, as
/// for one that was ended in a dialog of the system. Where the user closed
/// the window's wait for such a dialog, they know. Neither says anything of a
/// key that was to be linked: the card that asked for it is back as it was.
///
/// A dialog that is open while a link has none of its own is about something
/// else: it closes, and the request goes on.
///
/// Once the key answered and the answer is being stored there is nothing
/// left to end: the dialog stays for that moment, and what follows it says
/// what was done.
pub(super) fn cancel_key(view: &mut ViewState, now_ms: i64) -> Vec<Effect> {
    if view.keys.has_no_dialog() && view.key_dialog.take().is_some() || view.keys.is_kept() {
        return Vec::new();
    }
    let ended = view.end_key_request();
    view.key_dialog = None;
    // A hardware key that was not named keeps the name it was stored with.
    view.key_named = None;
    let Some(ended) = ended else {
        return Vec::new();
    };
    if view.keys.asker == KeyAsker::Window
        && let Some(text) = ended.task.cancelled()
    {
        view.failed(text, now_ms);
    }
    vec![Effect::CancelKey { request: ended.id }]
}

/// "Remove" of a row of "Your keys": asks first.
fn ask_remove_key(view: &mut ViewState, sources: &Sources, key: u32) {
    // It is on its way out: a party that takes its time is waited for once.
    // Or it is being linked, which is ended first.
    if view.keys.removing.contains(&key) || view.keys.asking() == Asking::Touch(key) {
        return;
    }
    let Some(stored) = sources
        .client
        .identity
        .iter()
        .flat_map(|identity| &identity.keys)
        .find(|stored| stored.id == key)
    else {
        return;
    };
    view.prompt = Some(Prompt::Confirm(Confirm::remove_key(
        key,
        &stored.label,
        stored.kind,
    )));
}

/// "Remove", confirmed.
pub(super) fn remove_key(view: &mut ViewState, key: u32) -> Vec<Effect> {
    view.keys.removing.push(key);
    vec![Effect::RemoveKey { key }]
}
