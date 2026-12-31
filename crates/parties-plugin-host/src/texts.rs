//! What a plugin says to people, in the form of the protocol, whose rules it
//! has to keep.

use parties_proto::v2::{self, plugin_argument, plugin_text::Kind};

#[cfg(feature = "server")]
use crate::bindings::server::parties::plugin::activities::Status;
use crate::bindings::types::{ArgumentValue, MomentPart, Text, Timed};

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
        ArgumentValue::Moment(moment) => {
            let part = match moment.part {
                MomentPart::Time => v2::PluginMomentPart::Time,
                MomentPart::Day => v2::PluginMomentPart::Day,
                MomentPart::DayAndTime => v2::PluginMomentPart::DayAndTime,
            };
            plugin_argument::Value::Moment(v2::PluginMoment {
                at_ms: moment.at_ms,
                part: part.into(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use parties_proto::v2::PluginMomentPart;

    use super::*;
    use crate::bindings::types::Moment;

    #[test]
    fn a_moment_keeps_its_time_and_its_part() {
        for (given, expected) in [
            (MomentPart::Time, PluginMomentPart::Time),
            (MomentPart::Day, PluginMomentPart::Day),
            (MomentPart::DayAndTime, PluginMomentPart::DayAndTime),
        ] {
            let value = wire_value(ArgumentValue::Moment(Moment {
                at_ms: 7,
                part: given,
            }));
            let plugin_argument::Value::Moment(moment) = value else {
                panic!("{value:?}");
            };
            assert_eq!((moment.at_ms, moment.part()), (7, expected));
        }
    }
}
