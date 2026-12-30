//! Asks and does what our interfaces have, and what they must refuse.

use crate::bindings::parties::plugin::activities::{self, Status};
use crate::bindings::parties::plugin::audio::{self, Layout};
use crate::bindings::parties::plugin::events::Event;
use crate::bindings::parties::plugin::party::{self, Right};
use crate::bindings::parties::plugin::settings::{self, Value};
use crate::bindings::parties::plugin::types::{Argument, ArgumentValue, Member, Message, Text};
use crate::bindings::parties::plugin::{chat, commands, time, views, voice};
use crate::bindings::wit_stream;
use crate::{number, told};

/// An event in one word.
pub fn word_for(event: &Event) -> String {
    match event {
        Event::Configured => "configured".to_owned(),
        Event::ActivityStarted(activity) if activity.resumed => format!("resumed-{}", activity.id),
        Event::ActivityStarted(activity) => format!("started-{}", activity.id),
        Event::ActivityEnded(id) => format!("ended-{id}"),
        Event::ViewOpened(view) => format!("opened-{}", view.id),
        Event::ViewClosed(id) => format!("closed-{id}"),
        Event::ViewMessage(message) => format!("message-{}", message.view),
        Event::VoiceJoined(presence) => format!("joined-{}", presence.member.id),
        Event::VoiceLeft(presence) => format!("left-{}", presence.member.id),
        Event::SoundEnded(end) => format!("silent-{}", end.sound),
        Event::Command(command) => format!("command-{}", command.name),
        Event::ChatMessage(message) => format!("chat-{}", message.id),
        Event::Stopping => "stopping".to_owned(),
    }
}

fn names(members: &[Member]) -> String {
    let names: Vec<_> = members.iter().map(|member| member.name.as_str()).collect();
    names.join(",")
}

pub fn members(ids: &[u64]) -> usize {
    party::members(ids).len()
}

fn message(argument: &str, count: usize) -> Text {
    let argument = Argument {
        name: "who".to_owned(),
        value: ArgumentValue::Text(argument.to_owned()),
    };
    Text::Message(Message {
        id: "playing".to_owned(),
        arguments: vec![argument; count],
    })
}

pub async fn ask(words: &[&str]) -> String {
    match words {
        ["members", ids @ ..] => {
            let ids: Vec<_> = ids.iter().map(|id| number(id)).collect();
            names(&party::members(&ids))
        }
        ["channels"] => {
            let channels = party::channels();
            let names: Vec<_> = channels
                .iter()
                .map(|channel| channel.name.as_str())
                .collect();
            names.join(",")
        }
        ["in-voice", channel] => names(&party::in_voice(number(channel))),
        ["allowed", member, channel] => {
            party::allowed(number(member), number(channel), Right::Write).to_string()
        }
        ["has-role-of", member, setting] => {
            format!("{:?}", party::has_role_of(number(member), setting))
        }
        ["setting", key] => match settings::get(key) {
            None => "none".to_owned(),
            Some(Value::Text(value)) => format!("text {value}"),
            Some(Value::Number(value)) => format!("number {value}"),
            Some(Value::Toggle(value)) => format!("toggle {value}"),
            Some(Value::Choice(value)) => format!("choice {value}"),
        },
        ["start", channel, member] => told(activities::start(number(channel), number(member))),
        ["status", activity, text] => status(activity, Text::Plain((*text).to_owned())),
        ["status-message", activity, text, count] => {
            status(activity, message(text, number(count) as usize))
        }
        ["no-status", activity] => {
            activities::set_status(number(activity), None);
            "ok".to_owned()
        }
        ["end", activity] => {
            activities::end(number(activity));
            "ok".to_owned()
        }
        ["send", view, len] => {
            let data = vec![b'm'; number(len) as usize];
            told(views::send(number(view), &data).map(|()| ""))
        }
        ["send-all", activity, text] => {
            told(views::send_all(number(activity), text.as_bytes()).map(|()| ""))
        }
        ["picture", activity, name, side, len] => {
            let data = png(number(side) as u32, number(len) as usize);
            told(views::set_picture(number(activity), name, &data).map(|()| ""))
        }
        ["no-picture", activity, name] => {
            told(views::set_picture(number(activity), name, &[]).map(|()| ""))
        }
        ["now"] => time::now().to_string(),
        ["play", activity] => {
            let (mut samples, heard) = wit_stream::new();
            let sound = audio::play(number(activity), Layout::Mono, heard);
            let answer = told(sound.map(|_| ""));
            // Nobody listens, and the plugin is told so.
            let left = samples.write_all(vec![0; 960]).await.len();
            format!("{answer} {left}")
        }
        ["answer", command] => {
            let answer = Text::Plain("late".to_owned());
            commands::answer(number(command), Ok(&answer)).to_string()
        }
        ["post", channel] => told(chat::post(number(channel), "hello".to_owned()).await),
        ["delete", message] => told(chat::delete(number(message)).await.map(|()| "")),
        ["listen", activity] => told(voice::listen(number(activity)).map(|_| "")),
        _ => format!("nobody can {words:?}"),
    }
}

fn status(activity: &str, text: Text) -> String {
    let status = Status {
        text,
        progress: None,
    };
    activities::set_status(number(activity), Some(&status));
    "ok".to_owned()
}

/// The start of a square picture, and zeros. Its header is all that is read.
fn png(side: u32, len: usize) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend_from_slice(&side.to_be_bytes());
    data.extend_from_slice(&side.to_be_bytes());
    data.extend_from_slice(&[8, 6, 0, 0, 0]);
    data.resize(len.max(data.len()), 0);
    data
}
