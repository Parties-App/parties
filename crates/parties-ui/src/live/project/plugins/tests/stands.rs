//! How a plugin stands: its line, its head and what is said of it.

use parties_proto::v2::{PluginCause, PluginState};

use super::*;
use crate::live::text;
use crate::model::{NoticeLook, PluginHead, PluginNotice, PluginTone, Press};

/// A row of the two tables: what the server says, and what the page does.
struct Row {
    state: i32,
    cause: PluginCause,
    is_update: bool,
    retry_in_ms: u64,
    stands: &'static str,
    /// For somebody who does not own the party, when it is something else.
    stands_other: Option<&'static str>,
    tone: PluginTone,
    head: Head,
    notice: Option<(NoticeLook, &'static str, &'static str)>,
    notice_other: Option<(NoticeLook, &'static str, &'static str)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Head {
    Switch,
    /// A switch at rest.
    Rests,
    /// The button that is due; nothing for others than the owner.
    Approve {
        turns_on: bool,
    },
}

const FAULT: PluginCause = PluginCause::Fault;

fn row(state: PluginState, stands: &'static str, tone: PluginTone) -> Row {
    Row {
        state: state as i32,
        cause: PluginCause::Unspecified,
        is_update: false,
        retry_in_ms: 0,
        stands,
        stands_other: None,
        tone,
        head: Head::Switch,
        notice: None,
        notice_other: None,
    }
}

fn failed(cause: PluginCause, retry_in_ms: u64, stands: &'static str) -> Row {
    Row {
        cause,
        retry_in_ms,
        ..row(PluginState::Failed, stands, PluginTone::Danger)
    }
}

/// Every row of "How a plugin stands" that this half of the page has. "NOON"
/// stands for the time of the next start.
fn table() -> Vec<Row> {
    use NoticeLook::{Danger as Red, Line, Neutral, Warning as Yellow};
    use PluginTone::{Danger, Muted, Warning};
    let until = "It stopped and starts again at NOON";
    vec![
        row(PluginState::Running, "On", Muted),
        Row {
            cause: PluginCause::TurnedOff,
            ..row(PluginState::Off, "Off", Muted)
        },
        row(PluginState::Off, "Off", Muted),
        Row {
            head: Head::Rests,
            notice: Some((
                Neutral,
                "The server is reading this plugin",
                "It has just started. This takes a moment.",
            )),
            ..row(PluginState::Checking, "Being checked", Muted)
        },
        row(PluginState::Preparing, "Getting ready", Muted),
        Row {
            stands_other: Some("Off until the owner approves it"),
            head: Head::Approve { turns_on: true },
            notice: Some((
                Yellow,
                "It waits for your approval",
                "It is installed and does nothing until what it may do is approved.",
            )),
            notice_other: Some((
                Yellow,
                "It waits for the owner of the party",
                "It is installed and does nothing until what it may do is approved.",
            )),
            ..row(
                PluginState::NeedsApproval,
                "Off until you approve it",
                Warning,
            )
        },
        Row {
            is_update: true,
            stands_other: Some("Off until the owner approves the update"),
            head: Head::Approve { turns_on: false },
            notice: Some((
                Line,
                "",
                "The new version is installed and stays off until you approve what it asks for now.",
            )),
            notice_other: Some((
                Line,
                "",
                "The new version is installed and stays off until the owner of the party approves \
                 what it asks for now.",
            )),
            ..row(
                PluginState::NeedsApproval,
                "Off until you approve the update",
                Warning,
            )
        },
        Row {
            notice: Some((
                Yellow,
                "Something is still missing",
                "Fill in what is marked below and save. It then starts by itself.",
            )),
            ..row(
                PluginState::NeedsSettings,
                "Off until it is set up",
                Warning,
            )
        },
        Row {
            tone: Warning,
            notice: Some((
                Yellow,
                "There is no room for it beside the others",
                "The plugins that are on use all this server has for them. Turn another one off, \
                 and this one starts by itself.",
            )),
            ..failed(
                PluginCause::NoRoom,
                90_000,
                "Off, no room beside the others",
            )
        },
        Row {
            head: Head::Rests,
            notice: Some((
                Yellow,
                "The file of this plugin is missing or damaged",
                "Add it once more and turn the plugin on. Its settings are still here.",
            )),
            notice_other: Some((
                Yellow,
                "The file of this plugin is missing or damaged",
                "The owner of the party has to add it once more. Its settings are still here.",
            )),
            ..row(PluginState::InstallAgain, "Its file is missing", Warning)
        },
        Row {
            head: Head::Rests,
            notice: Some((
                Red,
                "The server could not read this plugin",
                "Nothing was changed. The next start of the server tries again, or you add its \
                 file once more.",
            )),
            notice_other: Some((
                Red,
                "The server could not read this plugin",
                "Nothing was changed. The next start of the server tries again.",
            )),
            ..row(PluginState::Unreadable, "Could not be read", Danger)
        },
        Row {
            notice: Some((
                Red,
                until,
                "The plugin has a fault. If this goes on, turn it off and ask Harbour Works for a \
                 newer version.",
            )),
            ..failed(FAULT, 90_000, "Stopped, starts again at NOON")
        },
        Row {
            notice: Some((
                Red,
                until,
                "It used more memory than it may. If this goes on, turn it off and ask Harbour \
                 Works for a newer version.",
            )),
            ..failed(PluginCause::Memory, 60_000, "Stopped, starts again at NOON")
        },
        Row {
            notice: Some((
                Red,
                until,
                "The server could not do its part, and the plugin is not to blame. If this goes \
                 on, tell whoever runs the server.",
            )),
            ..failed(PluginCause::Server, 90_000, "Stopped, starts again at NOON")
        },
        Row {
            notice: Some((
                Red,
                "It stopped and starts again in a moment",
                "It took too long to answer. If this goes on, turn it off and ask Harbour Works \
                 for a newer version.",
            )),
            ..failed(
                PluginCause::NoAnswer,
                59_999,
                "Stopped, starts again in a moment",
            )
        },
        Row {
            notice: Some((
                Red,
                "It stopped and does not start again by itself",
                "The plugin has a fault. Turn it off and on to try once more.",
            )),
            // A cause the client does not know is a fault of the plugin.
            ..failed(PluginCause::Unspecified, 0, "Stopped")
        },
        Row {
            cause: PluginCause::EndedPreparing,
            notice: Some((
                Red,
                "The server ended while it got this plugin ready",
                "That is why the plugin is off. Turn it on to try once more.",
            )),
            ..row(PluginState::Off, "Off since the server ended", Danger)
        },
        // This is said over both cards.
        Row {
            cause: PluginCause::EndedOften,
            ..row(PluginState::Off, "Off since the server ended", Danger)
        },
        Row {
            state: 4242,
            ..row(PluginState::Unspecified, "Not running", Muted)
        },
    ]
}

fn plugin(row: &Row) -> ListedPlugin {
    let mut plugin = music();
    let info = &mut plugin.info;
    info.state = row.state;
    info.cause = row.cause as i32;
    info.is_update = row.is_update;
    info.retry_in_ms = row.retry_in_ms;
    plugin
}

fn head_of(head: &PluginHead) -> Option<Head> {
    Some(match head {
        PluginHead::Switch {
            press: Press::Rests,
            on: true,
        } => Head::Rests,
        PluginHead::Switch { on: true, press } => {
            assert_eq!(*press, Press::Acts);
            Head::Switch
        }
        PluginHead::Switch { .. } => panic!("the plugin is on"),
        PluginHead::Approve { turns_on, .. } => Head::Approve {
            turns_on: *turns_on,
        },
        PluginHead::Nothing => return None,
    })
}

#[test]
fn every_way_a_plugin_stands_has_its_words() {
    for row in table() {
        let time = text::clock(NOW + i64::try_from(row.retry_in_ms).unwrap());
        let timed = |text: &str| text.replace("NOON", &time);
        for owns in [true, false] {
            let (line, detail) = told(owns, plugin(&row));
            let whose = format!("{} {}", row.stands, if owns { "owner" } else { "other" });
            let stands = row.stands_other.filter(|_| !owns).unwrap_or(row.stands);
            assert_eq!(line.stands, timed(stands), "{whose}");
            assert_eq!(line.tone, row.tone, "{whose}");

            let head = match row.head {
                Head::Approve { .. } if !owns => None,
                head => Some(head),
            };
            assert_eq!(head_of(&detail.head), head, "{whose}");

            let notice = row.notice_other.filter(|_| !owns).or(row.notice);
            let notice = notice.map(|(look, title, text)| PluginNotice {
                look,
                title: timed(title),
                text: text.to_owned(),
            });
            let said: Vec<PluginNotice> = notice.into_iter().collect();
            assert_eq!(detail.notices, said, "{whose}");
        }
    }
}

#[test]
fn a_cause_the_client_does_not_know_is_a_fault() {
    let (_, detail) = owner(|info| {
        info.state = PluginState::Failed as i32;
        info.cause = 4242;
    });
    let said = "The plugin has a fault. Turn it off and on to try once more.";
    assert_eq!(detail.notices[0].text, said);
}

#[test]
fn nobody_is_sent_to_a_maker_without_a_name() {
    let (_, detail) = owner(|info| {
        info.state = PluginState::Failed as i32;
        info.cause = PluginCause::Memory as i32;
        info.retry_in_ms = 90_000;
        info.publisher.clear();
    });
    assert_eq!(detail.notices[0].text, "It used more memory than it may.");
}

#[test]
fn the_word_of_the_plugin_stands_under_what_is_said_of_its_state() {
    let own = PluginNotice {
        look: NoticeLook::Warning,
        title: "Before you use it".to_owned(),
        text: "Ask SoundCloud for a key first.".to_owned(),
    };
    let (_, detail) = owner(|info| info.notice.clone_from(&own.text));
    assert_eq!(detail.notices, std::slice::from_ref(&own));
    let (_, detail) = owner(|info| {
        info.notice.clone_from(&own.text);
        info.state = PluginState::Checking as i32;
    });
    assert_eq!(detail.notices.len(), 2);
    assert_eq!(detail.notices[1], own);
}

#[test]
fn a_time_beyond_all_times_does_not_overflow() {
    let (row, _) = owner(|info| {
        info.state = PluginState::Failed as i32;
        info.retry_in_ms = u64::MAX;
    });
    assert!(row.stands.starts_with("Stopped, starts again at"));
}
