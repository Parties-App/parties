//! What a plugin says to people, in the form of the protocol, whose rules it
//! has to keep.

use parties_proto::v2::{self, plugin_argument, plugin_text::Kind};

use crate::bindings::parties::plugin::activities::Status;
use crate::bindings::parties::plugin::types::{ArgumentValue, Text};

pub(crate) fn wire_status(status: Status) -> v2::ActivityStatus {
    v2::ActivityStatus {
        text: Some(wire_text(status.text)),
        progress: status.progress.map(|progress| v2::PluginTimed {
            start_ms: progress.start_ms,
            end_ms: progress.end_ms,
            paused_at_ms: progress.paused_at_ms,
        }),
    }
}

pub(crate) fn wire_text(text: Text) -> v2::PluginText {
    let kind = match text {
        Text::Plain(text) => Kind::Plain(text),
        Text::Message(message) => {
            let arguments = message.arguments.into_iter();
            let arguments = arguments.map(|argument| v2::PluginArgument {
                name: argument.name,
                value: Some(wire_value(argument.value)),
            });
            Kind::Message(v2::PluginMessage {
                id: message.id,
                arguments: arguments.collect(),
            })
        }
    };
    v2::PluginText { kind: Some(kind) }
}

fn wire_value(value: ArgumentValue) -> plugin_argument::Value {
    match value {
        ArgumentValue::Text(text) => plugin_argument::Value::Text(text),
        ArgumentValue::Number(number) => plugin_argument::Value::Number(number),
        ArgumentValue::Member(member) => plugin_argument::Value::MemberId(member),
    }
}
