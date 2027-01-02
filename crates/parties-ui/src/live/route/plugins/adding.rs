//! Adding a plugin from a file, and updating one: choose, read, ask, send.
//!
//! Every press about a file says which one it is for, and so does every answer
//! of the driver: what comes too late finds nothing. What is sent is the file
//! the dialog showed, known by its hash, and only while the party has what the
//! dialog said of it. Else it is read again, and the next question is another
//! one with a number of its own.

use std::path::PathBuf;
use std::sync::Arc;

use parties_core::{AddPluginError, PluginFile};

use super::super::super::effect::{AddingCall, AddingDone, Effect, PluginCall};
use super::super::super::project::plugins::{
    adds, asked_anew_notice, dialog, knows_all, name_in, next, not_added_notice,
};
use super::super::super::source::{SessionKey, SessionSource, Sources};
use super::super::super::text;
use super::super::super::view::{AddingStep, NotAdded, ViewState};
use super::call;
use crate::model::{AddNext, AddNumber, PluginDialog, Press, Prompt};
use crate::msg;

/// Begins `step` and makes the call that ends it.
fn begin(
    view: &mut ViewState,
    session: SessionKey,
    step: AddingStep,
    what: AddingCall,
) -> Vec<Effect> {
    let number = view.admin.plugins.adding.begin(session, step);
    call(session, PluginCall::Adding(number, what))
}

/// "Add from a file".
pub(super) fn add_from_file(view: &mut ViewState, session: &SessionSource) -> Option<Vec<Effect>> {
    let acts = session.data.owned() && adds(&view.admin.plugins, session.key) == Press::Acts;
    acts.then(|| choose(view, session.key))
}

fn choose(view: &mut ViewState, session: SessionKey) -> Vec<Effect> {
    begin(view, session, AddingStep::Choosing, AddingCall::Choose)
}

/// "Approve and add": what the dialog of this number showed goes to the party.
pub(super) fn approve(
    view: &mut ViewState,
    session: SessionKey,
    number: AddNumber,
) -> Option<Vec<Effect>> {
    let adding = view.admin.plugins.adding.numbered(session, number)?;
    let AddingStep::Asking { file, .. } = &adding.step else {
        return None;
    };
    if !knows_all(&file.abilities) {
        return None;
    }
    let (step, send) = sending(Arc::clone(file));
    adding.step = step;
    Some(call(session, PluginCall::Adding(number, send)))
}

/// The file goes to the party. One that the question called new is turned on.
fn sending(file: Arc<PluginFile>) -> (AddingStep, AddingCall) {
    let step = AddingStep::Sending {
        file: Arc::clone(&file),
        percent: 0,
    };
    let turns_on = !file.is_update();
    (step, AddingCall::Send { file, turns_on })
}

/// "Stop". The driver ends what is held no longer. The party may have had all
/// of the file in this moment: the list says.
pub(super) fn stop(view: &mut ViewState, session: SessionKey, number: AddNumber) {
    let plugins = &mut view.admin.plugins;
    let adding = plugins.adding.numbered(session, number);
    let stops = adding.is_some_and(|adding| {
        matches!(
            adding.step,
            AddingStep::Reading { .. } | AddingStep::Sending { .. }
        )
    });
    if stops {
        plugins.adding.end(session, number);
        plugins.hear(session);
    }
}

/// "Try again", with the same file: read once more when that failed, and else
/// sent without another question, as long as the one that was asked holds.
pub(super) fn again(
    view: &mut ViewState,
    session: &SessionSource,
    number: AddNumber,
    now_ms: i64,
) -> Option<Vec<Effect>> {
    let key = session.key;
    let why = failed(view, key, number)?;
    let is_there = session.data.connection.is_connected();
    if next(why, is_there) != AddNext::Again(Press::Acts) {
        return None;
    }
    let (step, what) = match why {
        NotAdded::Unread { path, .. } => reading(path.clone(), now_ms, false),
        NotAdded::Unsent { file, .. } => sending(Arc::clone(file)),
    };
    Some(begin(view, key, step, what))
}

/// "Choose another file".
pub(super) fn choose_another(
    view: &mut ViewState,
    session: SessionKey,
    number: AddNumber,
) -> Option<Vec<Effect>> {
    let why = failed(view, session, number)?;
    (next(why, true) == AddNext::AnotherFile).then(|| choose(view, session))
}

fn failed(view: &mut ViewState, session: SessionKey, number: AddNumber) -> Option<&NotAdded> {
    match &view.admin.plugins.adding.numbered(session, number)?.step {
        AddingStep::Failed { why, .. } => Some(why),
        _ => None,
    }
}

/// The dialog was closed without going on: nothing is held of the file.
pub(in crate::live::route) fn cancel(view: &mut ViewState) {
    let number = match &view.prompt {
        Some(Prompt::Plugin(PluginDialog::Add(offered))) => offered.number,
        Some(Prompt::Plugin(PluginDialog::NotAdded(failed))) => failed.number,
        _ => return,
    };
    let plugins = &mut view.admin.plugins;
    if let Some(session) = plugins.front() {
        plugins.adding.end(session, number);
    }
}

/// The file is read here. `is_anew`: the user has answered a question about it
/// already.
fn reading(path: PathBuf, since: i64, is_anew: bool) -> (AddingStep, AddingCall) {
    let step = AddingStep::Reading {
        path: path.clone(),
        since,
        is_said: false,
        is_anew,
    };
    (step, AddingCall::Read(path))
}

/// Only the owner adds. Of somebody who is that no more nothing goes on but
/// what is sent already, until the party answers, and what there is only to
/// read. Before a press, so that it finds nothing, and after every turn.
pub(super) fn follow_owners(view: &mut ViewState, sources: &Sources) {
    let owned = |key: SessionKey| {
        let session = sources.sessions.iter().find(|one| one.key == key);
        session.is_some_and(|session| session.data.owned())
    };
    view.admin.plugins.adding.keep(|session, step| match step {
        AddingStep::Sending { .. } | AddingStep::Arrived { .. } => true,
        AddingStep::Failed { why, .. } if next(why, true) == AddNext::Nothing => true,
        _ => owned(session),
    });
}

/// The dialog that is due for the party in front, when no other dialog is open.
/// One that the user left with its page does not come again.
pub(super) fn upkeep(view: &mut ViewState, front: Option<&SessionSource>) {
    let key = front.map(|session| session.key);
    let adding = &mut view.admin.plugins.adding;
    adding.leave_all_but(key);
    let is_free = match &view.prompt {
        None => true,
        Some(Prompt::Plugin(PluginDialog::Add(_) | PluginDialog::NotAdded(_))) => true,
        Some(_) => false,
    };
    let Some(session) = front.filter(|_| is_free) else {
        return;
    };
    let is_there = session.data.connection.is_connected();
    let due = adding.of(session.key);
    let due = due.and_then(|adding| Some((adding.number, dialog(adding, is_there)?)));
    let Some((number, due)) = due else {
        view.prompt = None;
        return;
    };
    view.prompt = Some(Prompt::Plugin(due));
    let adding = adding.numbered(session.key, number);
    if let Some(AddingStep::Asking { was_shown, .. } | AddingStep::Failed { was_shown, .. }) =
        adding.map(|adding| &mut adding.step)
    {
        *was_shown = true;
    }
}

/// Time went on: what did not work and no page shows is said in a notice, and
/// so is a question that waits for an answer once more.
pub(in crate::live::route) fn tick(view: &mut ViewState, now_ms: i64) {
    view.admin.plugins.tick(now_ms);
    for why in view.admin.plugins.take_unseen() {
        view.failed(not_added_notice(&why), now_ms);
    }
    for file in view.admin.plugins.take_untold() {
        view.failed(asked_anew_notice(&file), now_ms);
    }
}

/// What the driver says of the file with this number, as long as somebody
/// waits for it.
pub(super) fn settle(
    view: &mut ViewState,
    session: SessionKey,
    number: AddNumber,
    done: AddingDone,
    now_ms: i64,
) -> Vec<Effect> {
    let plugins = &mut view.admin.plugins;
    let Some(adding) = plugins.adding.numbered(session, number) else {
        return Vec::new();
    };
    match (&adding.step, done) {
        (AddingStep::Choosing, AddingDone::Chosen(Some(path))) => {
            let (step, read) = reading(path, now_ms, false);
            adding.step = step;
            return call(session, PluginCall::Adding(number, read));
        }
        (AddingStep::Choosing, AddingDone::Chosen(None)) => {
            plugins.adding.end(session, number);
        }
        (AddingStep::Reading { is_anew, .. }, AddingDone::Read(Ok(file))) => {
            adding.step = AddingStep::Asking {
                file,
                was_shown: false,
                untold_since: is_anew.then_some(now_ms),
            };
        }
        (AddingStep::Reading { path, .. }, AddingDone::Read(Err(error))) => {
            let path = path.clone();
            fails(
                view,
                session,
                number,
                NotAdded::Unread { path, error },
                now_ms,
            );
        }
        (AddingStep::Sending { file, .. }, AddingDone::Sent(percent)) => {
            let file = Arc::clone(file);
            adding.step = AddingStep::Sending { file, percent };
        }
        (AddingStep::Sending { file, .. }, AddingDone::Arrived) => {
            let file = Arc::clone(file);
            adding.step = AddingStep::Arrived { file };
        }
        (
            AddingStep::Sending { file, .. } | AddingStep::Arrived { file },
            AddingDone::Added { result, turned_on },
        ) => {
            let file = Arc::clone(file);
            if result == Err(AddPluginError::PartyChanged)
                && let Some(path) = file.path.clone()
            {
                // The question did not hold any more: here comes the right one.
                plugins.hear(session);
                let (step, read) = reading(path, now_ms, true);
                return begin(view, session, step, read);
            }
            if let Err(error) = result {
                fails(
                    view,
                    session,
                    number,
                    NotAdded::Unsent { file, error },
                    now_ms,
                );
                return Vec::new();
            }
            plugins.adding.end(session, number);
            plugins.adding.is_added(session, file.id.clone());
            plugins.hear(session);
            if let Some(Err(error)) = turned_on {
                let failed = msg::failed_turn_on_plugin(&name_in(&file));
                view.failed(text::refused(&failed, &error), now_ms);
            }
        }
        // An answer to what is not waited for.
        _ => {}
    }
    Vec::new()
}

/// It did not work: the page says so, and the list what the party has now.
fn fails(view: &mut ViewState, session: SessionKey, number: AddNumber, why: NotAdded, at: i64) {
    let plugins = &mut view.admin.plugins;
    if let Some(adding) = plugins.adding.numbered(session, number) {
        let was_shown = false;
        adding.step = AddingStep::Failed { why, at, was_shown };
    }
    plugins.hear(session);
}
