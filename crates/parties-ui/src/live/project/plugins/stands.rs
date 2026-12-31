//! How a plugin stands, in words: the line in the list and the notices over
//! the detail. The table is in `docs/design/specs/plugins.md`.

use parties_proto::v2::{PluginCause, PluginInfo, PluginState};

use super::super::super::text;
use super::super::super::view::{HeldPlugin, SOON_MS};
use super::said::{line, words};
use crate::l10n::sentences;
use crate::model::{NoticeLook, PluginNotice, PluginTone};
use crate::msg;

/// How a plugin stands, as the client tells the ways apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    On,
    Off,
    Checking,
    Preparing,
    New,
    Update,
    Incomplete,
    WithoutRoom,
    Missing,
    Unreadable,
    /// It starts again at this time.
    StoppedUntil(i64),
    StoppedBriefly,
    Stopped,
    EndedPreparing,
    EndedOften,
    Unknown,
}

fn standing(held: &HeldPlugin, now_ms: i64) -> Standing {
    let info = &held.plugin.info;
    match (info.state(), info.cause()) {
        (PluginState::Running, _) => Standing::On,
        (PluginState::Off, PluginCause::EndedPreparing) => Standing::EndedPreparing,
        (PluginState::Off, PluginCause::EndedOften) => Standing::EndedOften,
        (PluginState::Off, _) => Standing::Off,
        (PluginState::Checking, _) => Standing::Checking,
        (PluginState::Preparing, _) => Standing::Preparing,
        (PluginState::NeedsApproval, _) if info.is_update => Standing::Update,
        (PluginState::NeedsApproval, _) => Standing::New,
        (PluginState::NeedsSettings, _) => Standing::Incomplete,
        (PluginState::InstallAgain, _) => Standing::Missing,
        (PluginState::Unreadable, _) => Standing::Unreadable,
        (PluginState::Failed, PluginCause::NoRoom) => Standing::WithoutRoom,
        (PluginState::Failed, _) => match held.starts_at {
            None => Standing::Stopped,
            Some(at) if at.saturating_sub(now_ms) < SOON_MS => Standing::StoppedBriefly,
            Some(at) => Standing::StoppedUntil(at),
        },
        (PluginState::Unspecified, _) => Standing::Unknown,
    }
}

/// The second line of the row of a plugin, and its colour.
pub(super) fn stands(held: &HeldPlugin, is_owner: bool, now_ms: i64) -> (String, PluginTone) {
    use PluginTone::{Danger, Muted, Warning};
    let (text, tone) = match standing(held, now_ms) {
        Standing::On => (msg::plugins_is_on(), Muted),
        Standing::Off => (msg::plugins_is_off(), Muted),
        Standing::Checking => (msg::plugins_is_checking(), Muted),
        Standing::Preparing => (msg::plugins_is_preparing(), Muted),
        Standing::New if is_owner => (msg::plugins_is_new(), Warning),
        Standing::New => (msg::plugins_is_new_other(), Warning),
        Standing::Update if is_owner => (msg::plugins_is_update(), Warning),
        Standing::Update => (msg::plugins_is_update_other(), Warning),
        Standing::Incomplete => (msg::plugins_is_incomplete(), Warning),
        Standing::WithoutRoom => (msg::plugins_is_without_room(), Warning),
        Standing::Missing => (msg::plugins_is_missing(), Warning),
        Standing::Unreadable => (msg::plugins_is_unreadable(), Danger),
        Standing::StoppedUntil(at) => {
            return (msg::plugins_is_stopped_until(&text::clock(at)), Danger);
        }
        Standing::StoppedBriefly => (msg::plugins_is_stopped_briefly(), Danger),
        Standing::Stopped => (msg::plugins_is_stopped(), Danger),
        Standing::EndedPreparing | Standing::EndedOften => (msg::plugins_is_off_since(), Danger),
        Standing::Unknown => (msg::plugins_is_unknown(), Muted),
    };
    (text.to_owned(), tone)
}

/// What is to be said of a plugin: of its state first, then its own word.
pub(super) fn notices(held: &HeldPlugin, is_owner: bool, now_ms: i64) -> Vec<PluginNotice> {
    let info = &held.plugin.info;
    let own = words(&info.notice);
    let own = (!own.is_empty()).then(|| PluginNotice {
        look: NoticeLook::Warning,
        title: msg::plugins_says().to_owned(),
        text: own,
    });
    let of_its_state = of_the_state(standing(held, now_ms), info, is_owner);
    of_its_state.into_iter().chain(own).collect()
}

fn of_the_state(standing: Standing, info: &PluginInfo, is_owner: bool) -> Option<PluginNotice> {
    use NoticeLook::{Danger, Line, Neutral, Warning};
    let whose = |owner, other| if is_owner { owner } else { other };
    let (look, title, text) = match standing {
        Standing::On
        | Standing::Off
        | Standing::Preparing
        | Standing::Unknown
        // This is said over both cards.
        | Standing::EndedOften => return None,
        Standing::Checking => (
            Neutral,
            msg::plugins_checking(),
            msg::plugins_checking_text(),
        ),
        Standing::Unreadable => (
            Danger,
            msg::plugins_unreadable(),
            whose(
                msg::plugins_unreadable_text(),
                msg::plugins_unreadable_text_other(),
            ),
        ),
        Standing::Missing => (
            Warning,
            msg::plugins_missing(),
            whose(
                msg::plugins_missing_text(),
                msg::plugins_missing_text_other(),
            ),
        ),
        Standing::New => (
            Warning,
            whose(msg::plugins_new(), msg::plugins_new_other()),
            msg::plugins_new_text(),
        ),
        Standing::Update => (
            Line,
            "",
            whose(msg::plugins_update_text(), msg::plugins_update_text_other()),
        ),
        Standing::Incomplete => (
            Warning,
            msg::plugins_incomplete(),
            msg::plugins_incomplete_text(),
        ),
        Standing::WithoutRoom => (
            Warning,
            msg::plugins_without_room(),
            msg::plugins_without_room_text(),
        ),
        Standing::EndedPreparing => (
            Danger,
            msg::plugins_ended_preparing(),
            msg::plugins_ended_preparing_text(),
        ),
        Standing::StoppedUntil(at) => {
            let title = msg::plugins_stopped_until(&text::clock(at));
            return Some(stopped(title, why_goes_on(info)));
        }
        Standing::StoppedBriefly => {
            let title = msg::plugins_stopped_briefly().to_owned();
            return Some(stopped(title, why_goes_on(info)));
        }
        Standing::Stopped => {
            let why = sentences(because(info), msg::plugins_stopped_retry());
            return Some(stopped(msg::plugins_stopped().to_owned(), why));
        }
    };
    Some(PluginNotice {
        look,
        title: title.to_owned(),
        text: text.to_owned(),
    })
}

fn stopped(title: String, text: String) -> PluginNotice {
    PluginNotice {
        look: NoticeLook::Danger,
        title,
        text,
    }
}

/// Why a plugin stopped, in words of the client: what the server says is for
/// its log.
fn because(info: &PluginInfo) -> &'static str {
    match info.cause() {
        PluginCause::Memory => msg::plugins_because_memory(),
        PluginCause::NoAnswer => msg::plugins_because_no_answer(),
        PluginCause::Server => msg::plugins_because_server(),
        _ => msg::plugins_because_fault(),
    }
}

/// Why a plugin stopped that is tried again, and who can help if that does
/// not.
fn why_goes_on(info: &PluginInfo) -> String {
    let because = because(info);
    let publisher = line(&info.publisher);
    if info.cause() == PluginCause::Server {
        sentences(because, msg::plugins_goes_on_server())
    } else if publisher.is_empty() {
        because.to_owned()
    } else {
        sentences(because, &msg::plugins_goes_on(&publisher))
    }
}
