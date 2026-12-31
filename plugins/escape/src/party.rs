//! Asks and does what our interfaces have, and what they must refuse.

use crate::bindings::parties::plugin::activities::{self, StartError, Status};
use crate::bindings::parties::plugin::events::{Activity, Command, Event, Presence, ViewMessage};
use crate::bindings::parties::plugin::party::{self, Right};
use crate::bindings::parties::plugin::settings::{self, Value};
use crate::bindings::parties::plugin::types::{
    Argument, ArgumentValue, Member, Message, Text, Timed,
};
use crate::bindings::parties::plugin::{chat, commands, time, views, voice};
use crate::bindings::wasi::clocks::monotonic_clock::wait_for;
use crate::{name, number, told};

/// How long it waits before it tries again, in nanoseconds.
const SHORTLY: u64 = 50_000_000;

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
        Event::VoiceJoined(presence) => format!("joined-{}", who_and_where(presence)),
        Event::VoiceLeft(presence) => format!("left-{}", who_and_where(presence)),
        Event::SoundEnded(end) => format!("{:?}-{}", end.reason, end.sound),
        Event::Command(command) => format!("command-{}", command.name),
        Event::ChatMessage(message) => format!("chat-{}", message.id),
        Event::Stopping => "stopping".to_owned(),
    }
}

/// Tells every page of the activity what somebody pressed on theirs.
pub fn pressed(message: &ViewMessage, what: &str) {
    let text = format!("answer {} {what}", message.member);
    // They may all be closed by now.
    let _ = views::send_all(message.activity, text.as_bytes());
}

/// Who gave a command and where, as the plugin learns it.
pub fn place_of(command: &Command) -> String {
    let id = |id: Option<u64>| id.map_or_else(|| "none".to_owned(), |id| id.to_string());
    format!(
        "{} in {} room {} activity {}",
        command.member.id,
        command.channel,
        id(command.room),
        id(command.activity),
    )
}

/// What the plugin learns of a message of a page beside its text.
pub fn origin_of(message: &ViewMessage) -> String {
    let ViewMessage {
        view,
        activity,
        member,
        ..
    } = message;
    format!("page {view} of {activity} by {member}")
}

fn who_and_where(presence: &Presence) -> String {
    format!("{}-{}", presence.channel, presence.member.id)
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
        ["status-timed", activity, start, end, paused] => {
            let progress = Timed {
                start_ms: number(start),
                end_ms: number(end),
                paused_at_ms: (*paused != "none").then(|| number(paused)),
            };
            let text = Text::Plain("timed".to_owned());
            let progress = Some(progress);
            activities::set_status(number(activity), Some(&Status { text, progress }));
            "ok".to_owned()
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
        ["send-all", activity, text @ ..] => {
            let text = text.join(" ");
            told(views::send_all(number(activity), text.as_bytes()).map(|()| ""))
        }
        // So many messages of this length to every page, each with its number.
        ["pour", activity, count, len] => {
            for index in 0..number(count) {
                let text = format!("{index:<0$}", number(len) as usize);
                if let Err(error) = views::send_all(number(activity), text.as_bytes()) {
                    return format!("{index} then {}", name(&error));
                }
            }
            "poured".to_owned()
        }
        ["picture", activity, name, side, len] => {
            let data = png(number(side) as u32, number(len) as usize);
            told(views::set_picture(number(activity), name, &data).map(|()| ""))
        }
        ["no-picture", activity, name] => {
            told(views::set_picture(number(activity), name, &[]).map(|()| ""))
        }
        ["now"] => time::now().to_string(),
        ["answer", command, text] => {
            let answer = Text::Plain((*text).to_owned());
            commands::answer(number(command), Ok(&answer)).to_string()
        }
        ["answer-error", command, text] => {
            let answer = Text::Plain((*text).to_owned());
            commands::answer(number(command), Err(&answer)).to_string()
        }
        ["post", channel, text] => told(chat::post(number(channel), (*text).to_owned()).await),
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

/// Gives an activity a line as long as may be, ends it, and starts another in
/// its place as soon as it can.
pub async fn replace(activity: &Activity) {
    let longest = "\u{1F0A1}".repeat(128);
    status(&activity.id.to_string(), message(&longest, 8));
    // Long enough for the line to be seen.
    wait_for(SHORTLY / 10).await;
    activities::end(activity.id);
    let start = || activities::start(activity.channel, activity.started_by);
    while matches!(start(), Err(StartError::TooMany)) {
        wait_for(SHORTLY).await;
    }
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
