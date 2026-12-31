//! What a plugin says to people, in the form of the protocol, whose rules it
//! has to keep.

use parties_proto::v2::{self, plugin_argument, plugin_text::Kind};

#[cfg(feature = "server")]
use crate::bindings::server::parties::plugin::activities::Status;
use crate::bindings::types::{ArgumentValue, Text, Timed};

#[cfg(feature = "server")]
pub(crate) fn wire_status(status: Status) -> v2::ActivityStatus {
    v2::ActivityStatus {
        text: Some(wire_text(status.text)),
        progress: status.progress.as_ref().map(wire_timed),
    }
}

pub(crate) fn wire_timed(timed: &Timed) -> v2::PluginTimed {
    v2::PluginTimed {
        start_ms: timed.start_ms,
        end_ms: timed.end_ms,
        paused_at_ms: timed.paused_at_ms,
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
