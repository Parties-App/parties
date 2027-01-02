//! What a server says of its plugins: their list, what one wrote, what runs of
//! one and what one answers; and the command a member gives one.

use core::mem::discriminant;

use parties_proto::limits::{
    MAX_ACTIVITY_STATUS_CHARS, MAX_PLUGIN_ANSWER_CHARS, MAX_PLUGIN_COMMAND_ARGUMENT_CHARS,
    MAX_PLUGIN_COMMAND_LEN, MAX_PLUGIN_LOG_LINE_LEN, MAX_PLUGIN_LOG_LINES,
    MAX_PLUGIN_TEXT_ARGUMENTS, MAX_PLUGINS, MAX_PLUGINS_INCLUDED,
};
use parties_proto::plugins;
use parties_proto::v2::event::Body;
use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;
use parties_proto::v2::response::Payload;
use parties_proto::v2::{
    Activity, FetchPluginLogResult, PluginPage, RunCommand, RunCommandResult, server_frame,
};

use super::{FROM_SERVER, room};
use crate::Reached;
use crate::alloc::bounded;

/// The list, out of a frame of this length.
pub(super) fn list(len: usize, page: PluginPage) -> Reached {
    let read = bounded(room(len, FROM_SERVER), || plugins::listed(page));
    if let Ok(read) = &read {
        assert!(read.plugins.len() <= MAX_PLUGINS);
        assert!(read.included.len() <= MAX_PLUGINS_INCLUDED);
        let again = plugins::listed(plugins::page(read.clone()));
        assert_eq!(again.as_ref(), Ok(read), "a list changed on its way");
    }
    Reached::at(("plugins", read.err().map(|e| discriminant(&e))))
}

/// What a frame says of plugins; `None` for one that says nothing of them.
pub(super) fn said(len: usize, kind: &server_frame::Kind) -> Option<Reached> {
    match kind {
        server_frame::Kind::Response(response) => match response.payload.as_ref()? {
            Payload::FetchPluginLog(lines) => Some(log(len, lines.clone())),
            Payload::RunCommand(answer) => Some(command_answer(len, answer)),
            _ => None,
        },
        server_frame::Kind::Event(event) => match event.body.as_ref()? {
            Body::ActivityStarted(started) => {
                let activity = started.activity.as_ref()?;
                Some(line("a start", activity, len))
            }
            Body::ActivityUpdated(updated) => {
                let activity = Activity {
                    plugin_id: "org.example.dice".to_owned(),
                    status: updated.status.clone(),
                    ..Activity::default()
                };
                Some(line("a line", &activity, len))
            }
            _ => None,
        },
    }
}

/// A command, as any member may send it.
pub(super) fn command(request: &RunCommand) -> Reached {
    let checked = bounded(0, || plugins::check_command(request));
    if checked.is_ok() {
        assert!(!request.plugin_id.is_empty());
        assert!((1..=MAX_PLUGIN_COMMAND_LEN).contains(&request.name.len()));
        assert!(request.arguments.chars().count() <= MAX_PLUGIN_COMMAND_ARGUMENT_CHARS);
    }
    Reached::at((
        "a command for a plugin",
        checked.err().map(|e| discriminant(&e)),
    ))
}

/// An activity that is taken has a line every client can lay out.
pub(super) fn line(what: &str, activity: &Activity, len: usize) -> Reached {
    let checked = bounded(room(len, FROM_SERVER), || plugins::check_activity(activity));
    let status = activity.status.as_ref();
    if let Some(status) = status.filter(|_| checked.is_ok()) {
        let text = status.text.as_ref().and_then(|text| text.kind.as_ref());
        fits(text, MAX_ACTIVITY_STATUS_CHARS);
        if let Some(passes) = &status.progress {
            let whole = passes.start_ms..=passes.end_ms;
            assert!(!whole.is_empty());
            assert!(passes.paused_at_ms.is_none_or(|at| whole.contains(&at)));
        }
    }
    Reached::at((
        what,
        status.is_some(),
        checked.err().map(|e| discriminant(&e)),
    ))
}

fn command_answer(len: usize, answer: &RunCommandResult) -> Reached {
    let checked = bounded(room(len, FROM_SERVER), || plugins::check_answer(answer));
    let text = answer.text.as_ref();
    if let Some(text) = text.filter(|_| checked.is_ok()) {
        fits(text.kind.as_ref(), MAX_PLUGIN_ANSWER_CHARS);
    }
    Reached::at((
        "an answer of a plugin",
        text.is_some(),
        checked.err().map(|e| discriminant(&e)),
    ))
}

/// A text of a plugin that is taken is there, and has no more than this.
fn fits(text: Option<&Kind>, most: usize) {
    match text.expect("a text that is taken is there") {
        Kind::Plain(text) => assert!(text.chars().count() <= most),
        Kind::Message(message) => {
            assert!(message.arguments.len() <= MAX_PLUGIN_TEXT_ARGUMENTS);
            for argument in &message.arguments {
                match &argument.value {
                    Some(Value::Text(text)) => assert!(text.chars().count() <= most),
                    Some(Value::Number(number)) => assert!(number.is_finite()),
                    _ => {}
                }
            }
        }
    }
}

/// The log of a plugin, which a reader checks before it shows any of it.
fn log(len: usize, log: FetchPluginLogResult) -> Reached {
    let checked = bounded(room(len, FROM_SERVER), || plugins::check_log(&log));
    let lines = log.lines.len();
    if checked.is_ok() {
        assert!(lines <= MAX_PLUGIN_LOG_LINES);
        assert!(
            log.lines
                .iter()
                .all(|line| line.text.len() <= MAX_PLUGIN_LOG_LINE_LEN)
        );
    }
    // What a server makes of these lines, a reader takes.
    let again = plugins::log(log.lines);
    assert!(again.lines.len() <= lines.min(MAX_PLUGIN_LOG_LINES));
    if checked.is_ok() {
        assert_eq!(
            plugins::check_log(&again),
            Ok(()),
            "a log changed on its way"
        );
    }
    Reached::at((
        "the log of a plugin",
        checked.err().map(|e| discriminant(&e)),
    ))
}
