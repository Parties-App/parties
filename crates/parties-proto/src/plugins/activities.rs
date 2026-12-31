//! What the messages about activities and commands may hold
//! (`docs/architecture/21-plugins.md` section 6). The host of the plugins asks
//! here before it passes on what one says, and a client before it shows it.
//! How long a message of a plugin gets is known to the client alone, which
//! formats and cuts it; here its parts are held to the same length.

use super::{PluginError, check_id, count, present, within};
use crate::limits::{
    MAX_ACTIVITY_STATUS_CHARS, MAX_PLUGIN_ANSWER_CHARS, MAX_PLUGIN_COMMAND_ARGUMENT_CHARS,
    MAX_PLUGIN_COMMAND_LEN, MAX_PLUGIN_MOMENT_MS, MAX_PLUGIN_TEXT_ARGUMENTS,
    MAX_PLUGIN_TEXT_KEY_CHARS,
};
use crate::v2::plugin_argument::Value;
use crate::v2::plugin_text::Kind;
use crate::v2::{
    Activity, ActivityStatus, PluginArgument, PluginCommandOutcome, PluginMessage, PluginText,
    PluginTimed, RunCommand, RunCommandResult,
};

/// Checks `RunCommand`.
///
/// # Errors
///
/// A [`PluginError`]: the plugin or the command is not named, or something is
/// too long.
pub fn check_command(request: &RunCommand) -> Result<(), PluginError> {
    check_id(&request.plugin_id)?;
    present(
        "the name of the command",
        &request.name,
        MAX_PLUGIN_COMMAND_LEN,
    )?;
    chars(
        "what is behind the command",
        &request.arguments,
        MAX_PLUGIN_COMMAND_ARGUMENT_CHARS,
    )
}

/// Checks an activity of `Ready` or of `ActivityStarted`.
///
/// # Errors
///
/// A [`PluginError`] with the first rule that is broken.
pub fn check_activity(activity: &Activity) -> Result<(), PluginError> {
    check_id(&activity.plugin_id)?;
    let status = activity.status.as_ref();
    status.map_or(Ok(()), check_status)
}

/// Checks the status of an activity.
///
/// # Errors
///
/// A [`PluginError`]: there is no text, or it or the time breaks a rule.
pub fn check_status(status: &ActivityStatus) -> Result<(), PluginError> {
    let text = status.text.as_ref();
    let text = text.ok_or(PluginError::Missing("the text of the status"))?;
    check_text(text, MAX_ACTIVITY_STATUS_CHARS)?;
    status.progress.as_ref().map_or(Ok(()), check_timed)
}

/// Checks a stretch of time that is shown as it passes.
///
/// # Errors
///
/// [`PluginError::BadTime`]: it ends before it begins, or stands still outside
/// of it.
pub fn check_timed(timed: &PluginTimed) -> Result<(), PluginError> {
    let whole = timed.start_ms..=timed.end_ms;
    let is_outside = |at: &u64| !whole.contains(at);
    if whole.is_empty() || timed.paused_at_ms.as_ref().is_some_and(is_outside) {
        return Err(PluginError::BadTime);
    }
    Ok(())
}

/// Checks what became of a command.
///
/// # Errors
///
/// A [`PluginError`]: the plugin answered and its text is not there, or the
/// text breaks a rule.
pub fn check_answer(answer: &RunCommandResult) -> Result<(), PluginError> {
    match (&answer.text, answer.outcome()) {
        (Some(text), _) => check_answer_text(text),
        (None, PluginCommandOutcome::Answered | PluginCommandOutcome::Failed) => {
            Err(PluginError::Missing("the text of the answer"))
        }
        (None, _) => Ok(()),
    }
}

/// Checks the text of an answer to a command.
///
/// # Errors
///
/// A [`PluginError`] with the first rule that is broken.
pub fn check_answer_text(text: &PluginText) -> Result<(), PluginError> {
    check_text(text, MAX_PLUGIN_ANSWER_CHARS)
}

/// Checks a text of a plugin that has `most` characters at most, as has every
/// argument of a message. A kind this version does not know is not there.
///
/// # Errors
///
/// A [`PluginError`] with the first rule that is broken.
pub fn check_text(text: &PluginText, most: usize) -> Result<(), PluginError> {
    match &text.kind {
        None => Err(PluginError::Missing("a text")),
        Some(Kind::Plain(text)) => chars("a text", text, most),
        Some(Kind::Message(message)) => check_message(message, most),
    }
}

fn check_message(message: &PluginMessage, most: usize) -> Result<(), PluginError> {
    chars(
        "the name of a message",
        &message.id,
        MAX_PLUGIN_TEXT_KEY_CHARS,
    )?;
    let arguments = &message.arguments;
    count("arguments", arguments.len(), MAX_PLUGIN_TEXT_ARGUMENTS)?;
    let mut arguments = arguments.iter();
    arguments.try_for_each(|argument| check_argument(argument, most))
}

fn check_argument(argument: &PluginArgument, most: usize) -> Result<(), PluginError> {
    let name = &argument.name;
    chars("the name of an argument", name, MAX_PLUGIN_TEXT_KEY_CHARS)?;
    match &argument.value {
        Some(Value::Text(text)) => chars("an argument", text, most),
        Some(Value::Number(number)) if !number.is_finite() => Err(PluginError::NotFinite),
        Some(Value::Moment(moment)) if moment.at_ms > MAX_PLUGIN_MOMENT_MS => {
            Err(PluginError::LateMoment)
        }
        _ => Ok(()),
    }
}

fn chars(what: &'static str, text: &str, most: usize) -> Result<(), PluginError> {
    // Four bytes are the most of a character, so few texts are counted.
    within(what, text, most * 4)?;
    let found = text.chars().count();
    if found > most {
        Err(PluginError::TooManyChars { what, found, most })
    } else {
        Ok(())
    }
}
