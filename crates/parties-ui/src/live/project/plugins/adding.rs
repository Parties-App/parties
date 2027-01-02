//! A plugin that is added from a file, in the words of the page: how far it
//! is, the question before it is sent, and why it did not work.
//!
//! The name of the file is text of whoever made it, and so is everything that
//! stands in it.

use std::path::Path;

use parties_core::{AddPluginError, PluginFile, PluginFileError};
use parties_proto::limits::{MAX_PLUGIN_PACKAGE_LEN, MAX_PLUGINS};
use parties_proto::v2::PluginPackageFault;

use super::abilities::{abilities, knows_all};
use super::is_checking;
use super::said::line;
use crate::l10n::sentences;
use crate::live::limits::MAX_FILE_NAME_SHOWN;
use crate::live::source::SessionKey;
use crate::live::text::{request_error_text, size, transfer_error_text};
use crate::live::view::{Adding, AddingStep, NotAdded, PluginsView};
use crate::model::{
    AddNext, PluginDialog, PluginNotAdded, PluginOffered, PluginOnItsWay, PluginStep, Press,
};
use crate::msg;

/// What "Add from a file" does now: nothing while one is on its way from here,
/// nor while the server still reads what it has.
pub(in crate::live) fn adds(plugins: &PluginsView, session: SessionKey) -> Press {
    let page = plugins.page.as_ref().filter(|page| page.session == session);
    let mut list = page.iter().filter_map(|page| page.list.as_ref()).flatten();
    if plugins.adding.of(session).is_some() {
        Press::Waits
    } else if list.any(|held| is_checking(&held.plugin.info)) {
        Press::Rests
    } else {
        Press::Acts
    }
}

/// The notice over both cards, when there is something to say.
pub(super) fn on_its_way(adding: &Adding) -> Option<PluginOnItsWay> {
    let (name, step) = match &adding.step {
        AddingStep::Reading {
            path,
            is_said: true,
            ..
        } => (file_name(path), PluginStep::Reading),
        AddingStep::Sending { file, percent } => (name_in(file), PluginStep::Sending(*percent)),
        AddingStep::Arrived { file } => (name_in(file), PluginStep::Checking),
        AddingStep::Choosing
        | AddingStep::Reading { .. }
        | AddingStep::Asking { .. }
        | AddingStep::Failed { .. } => return None,
    };
    Some(PluginOnItsWay {
        number: adding.number,
        name,
        step,
    })
}

/// The dialog that is due. `is_there`: the party can be reached.
pub(in crate::live) fn dialog(adding: &Adding, is_there: bool) -> Option<PluginDialog> {
    match &adding.step {
        AddingStep::Asking { file, .. } => Some(PluginDialog::Add(PluginOffered {
            number: adding.number,
            name: name_in(file),
            is_update: file.is_update(),
            about: about(file),
            abilities: abilities(&file.abilities, file.is_update()),
            approves: knows_all(&file.abilities),
        })),
        AddingStep::Failed { why, .. } => {
            let (title, text) = not_added(why);
            Some(PluginDialog::NotAdded(PluginNotAdded {
                number: adding.number,
                title,
                text,
                next: next(why, is_there),
            }))
        }
        _ => None,
    }
}

/// The same in one notice, for who does not see the page.
pub(in crate::live) fn not_added_notice(why: &NotAdded) -> String {
    let name = match why {
        NotAdded::Unread { path, .. } => file_name(path),
        NotAdded::Unsent { file, .. } => name_in(file),
    };
    sentences(&msg::failed_add_plugin(&name), &not_added(why).1)
}

/// That the question about a file waits to be answered once more, for who does
/// not see the page.
pub(in crate::live) fn asked_anew_notice(file: &PluginFile) -> String {
    let failed = msg::failed_add_plugin(&name_in(file));
    sentences(&failed, msg::plugins_add_look_again())
}

/// What there is to do about it.
pub(in crate::live) fn next(why: &NotAdded, is_there: bool) -> AddNext {
    match why {
        NotAdded::Unread { error, .. } => match error {
            PluginFileError::List(_) => AddNext::Again(Press::Acts),
            PluginFileError::Io(_) | PluginFileError::Refused { .. } => AddNext::AnotherFile,
        },
        NotAdded::Unsent { error, .. } => match error {
            AddPluginError::Refused { .. } | AddPluginError::FileChanged => AddNext::AnotherFile,
            AddPluginError::AnotherOnItsWay
            | AddPluginError::StillRemoving
            | AddPluginError::Failed(_) => AddNext::Again(Press::Acts),
            AddPluginError::Disconnected if is_there => AddNext::Again(Press::Acts),
            AddPluginError::Disconnected => AddNext::Again(Press::Rests),
            AddPluginError::Full
            | AddPluginError::PartyChanged
            | AddPluginError::NotWhatWasShown
            | AddPluginError::NotApproved(_) => AddNext::Nothing,
        },
    }
}

/// The title of the dialog that says it, and why.
fn not_added(why: &NotAdded) -> (String, String) {
    match why {
        NotAdded::Unread { path, error } => {
            let file = || file_name(path);
            let text = match error {
                PluginFileError::Refused { fault, .. } => refused(&file(), *fault),
                PluginFileError::Io(_) => msg::plugins_file_unreadable(&file()),
                PluginFileError::List(error) => request_error_text(error),
            };
            (msg::plugins_file_refused().to_owned(), text)
        }
        NotAdded::Unsent { file, error } => not_taken(file, error),
    }
}

fn not_taken(file: &PluginFile, error: &AddPluginError) -> (String, String) {
    let name = name_in(file);
    let is_not_there = || {
        if file.is_update() {
            msg::plugins_not_updated(&name)
        } else {
            msg::plugins_not_added(&name)
        }
    };
    match error {
        AddPluginError::Refused { fault } => (
            msg::plugins_file_refused().to_owned(),
            refused(&file.path.as_deref().map_or(name, file_name), *fault),
        ),
        AddPluginError::FileChanged => (is_not_there(), msg::plugins_file_changed().to_owned()),
        AddPluginError::AnotherOnItsWay => (is_not_there(), msg::plugins_add_another().to_owned()),
        AddPluginError::StillRemoving => (is_not_there(), msg::plugins_add_removing(&name)),
        AddPluginError::Full => (is_not_there(), msg::plugins_add_full(MAX_PLUGINS)),
        AddPluginError::Disconnected => (
            msg::plugins_may_be_missing(&name),
            msg::plugins_add_disconnected().to_owned(),
        ),
        // After the first of these another question is asked instead.
        AddPluginError::PartyChanged | AddPluginError::NotWhatWasShown => (
            msg::plugins_not_approved(&name),
            msg::plugins_add_other_file(&name),
        ),
        AddPluginError::NotApproved(error) => (
            msg::plugins_not_approved(&name),
            sentences(msg::plugins_add_not_approved(), &request_error_text(error)),
        ),
        AddPluginError::Failed(error) => (is_not_there(), transfer_error_text(error)),
    }
}

/// What is wrong with a package, whoever found it.
fn refused(file: &str, fault: PluginPackageFault) -> String {
    match fault {
        PluginPackageFault::NoPackage => msg::plugins_file_none(file),
        PluginPackageFault::TooLarge => {
            msg::plugins_file_too_large(file, &size(MAX_PLUGIN_PACKAGE_LEN as u64))
        }
        PluginPackageFault::Newer => msg::plugins_file_newer(file),
        PluginPackageFault::Older => msg::plugins_file_older(file),
        PluginPackageFault::Damaged | PluginPackageFault::Unspecified => {
            msg::plugins_file_damaged(file)
        }
    }
}

fn about(file: &PluginFile) -> String {
    let (version, publisher) = (line(&file.version), line(&file.publisher));
    match file.installed.as_ref().filter(|_| file.is_update()) {
        Some(old) => msg::plugins_update_text_file(&version, &line(&old.version), &publisher),
        None => msg::plugins_add_text(&version, &publisher),
    }
}

/// What the plugin in the file is called: by its name, or by its id when
/// nobody could see that.
pub(in crate::live) fn name_in(file: &PluginFile) -> String {
    let name = line(&file.name);
    if name.is_empty() {
        line(&file.id)
    } else {
        name
    }
}

/// The name of a file and never where it is, without what would change how
/// the text around it is seen. A long one is cut in its middle: its ending
/// says what the file is.
fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = line(&name);
    if name.is_empty() {
        return msg::plugins_file_unnamed().to_owned();
    }
    let length = name.chars().count();
    if length <= MAX_FILE_NAME_SHOWN {
        return name;
    }
    let half = MAX_FILE_NAME_SHOWN / 2;
    let begins: String = name.chars().take(half).collect();
    let ends: String = name.chars().skip(length - half + 1).collect();
    format!("{begins}\u{2026}{ends}")
}
