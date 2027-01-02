//! The page of an activity as its frame shows it, whether one can be opened at
//! all, and the question before the first.
//!
//! What a frame says is chosen by how the engine ended the page. No word of it is
//! the plugin's but its name and that of its maker.

use parties_core::{CodeFault, CodeStage, PageCodeName, PartError, PluginPageEnd};
use parties_perm::activities::takes_part;
use parties_proto::v2::{self, ChannelKind};
use parties_store::settings::TrustedPlugin;

use super::activities::{activity_name, may_end};
use super::chat::chat_permissions;
use crate::live::source::{PartyData, SessionSource, Sources};
use crate::live::view::{OpenPage, PageEnd, PageNames, PageOf, PageStage, ViewState};
use crate::model::{
    ActivityPage, ActivityRef, Confirm, PageNotice, PageOffer, PageStands, Prompt, RoomId,
};
use crate::msg;

/// The page of an activity, if the user can open one now: the party is
/// connected, the plugin runs and has one, what the party says of it is here, and
/// the user may take part.
pub(in crate::live) fn page_of(
    sources: &Sources,
    activity: ActivityRef,
    now_ms: i64,
) -> Option<PageOf> {
    let session = sources.session_of(activity.party.0)?;
    let found = session.data.plugins.activities.get(activity.id)?;
    page_in(session, activity, found, now_ms)
}

pub(super) fn page_in(
    session: &SessionSource,
    activity: ActivityRef,
    found: &v2::Activity,
    now_ms: i64,
) -> Option<PageOf> {
    let data = &session.data;
    if !data.connection.is_connected() {
        return None;
    }
    let (plugin, code) = plugin_of(data, &found.plugin_id)?;
    let room = data.channel(found.channel_id, ChannelKind::Voice)?;
    let held = chat_permissions(data, room.id, now_ms);
    held.contains(takes_part(true)).then(|| PageOf {
        session: session.key,
        activity,
        room: room.id,
        code,
        plugin,
        names: names_of(data, found),
    })
}

/// The plugin with this id as it is now, with its maker, and the code of its
/// pages. The maker is asked about before anything is opened. What is here of a
/// version before is not what would run.
pub(in crate::live) fn plugin_of(
    data: &PartyData,
    plugin_id: &str,
) -> Option<(TrustedPlugin, PageCodeName)> {
    let plugin = data.plugins.running.get(plugin_id)?;
    let face = data.plugins.faces.get(plugin_id)?;
    let of_now = plugin.face.as_ref().map(|part| &part.sha512[..]);
    let is_of_now = of_now == Some(&face.sha512()[..]);
    let code = PageCodeName::of(plugin).filter(|_| is_of_now)?;
    let plugin = TrustedPlugin {
        party: data.server_key,
        plugin: plugin.id.clone(),
        publisher: face.publisher().to_owned(),
    };
    Some((plugin, code))
}

/// What the frame of a page calls the activity, its channel and who started it.
pub(in crate::live) fn names_of(data: &PartyData, found: &v2::Activity) -> PageNames {
    let channel = data.channels.get(found.channel_id);
    PageNames {
        activity: activity_name(data, &found.plugin_id),
        channel: channel.map(|it| it.name.clone()).unwrap_or_default(),
        started_by: data.member_name(found.started_by).to_owned(),
    }
}

/// The question before the first page of a plugin.
pub(in crate::live) fn confirm_open(sources: &Sources, of: &PageOf) -> Prompt {
    let party = sources.party_name(of.activity.party.0);
    let names = (of.names.activity.as_str(), party.as_str());
    Prompt::Confirm(Confirm::open_activity(
        of.activity,
        names,
        &of.plugin.publisher,
    ))
}

/// The page that is open.
pub(super) fn open_page(view: &ViewState, sources: &Sources, now_ms: i64) -> Option<ActivityPage> {
    let page = view.activities.pages.open()?;
    let of = &page.of;
    let session = sources.sessions.iter().find(|it| it.key == of.session)?;
    let data = &session.data;
    let found = data.plugins.activities.get(of.activity.id);
    Some(ActivityPage {
        number: page.number(),
        activity: of.activity,
        room: RoomId(of.room),
        name: of.names.activity.clone(),
        picture: data.plugin_icons.picture_of(&of.plugin.plugin).icon,
        started_by: of.names.started_by.clone(),
        // It may go on for the others after this page is over.
        can_end: found.is_some_and(|found| may_end(data, found, now_ms)),
        on_canvas: page.in_front,
        opened_last: page.opened_last,
        full_screen: page.fills_screen(),
        stands: match &page.stage {
            PageStage::Opening => PageStands::Opening,
            PageStage::GettingReady { done, waits } => PageStands::GettingReady {
                done: *done,
                waits: *waits,
            },
            PageStage::StartingAgain => PageStands::StartingAgain,
            PageStage::Open if data.connection.is_connected() => PageStands::Open,
            PageStage::Open | PageStage::Away => PageStands::Lost,
            PageStage::Over(end) => {
                let mut notice = notice(page, end, &sources.party_name(of.activity.party.0));
                // Nothing is offered that cannot be had now.
                if notice.offers.opens() && page_of(sources, of.activity, now_ms).is_none() {
                    notice.offers = PageOffer::Nothing;
                }
                PageStands::Over(notice)
            }
        },
    })
}

/// What the frame offers to press for `end`.
pub(in crate::live) const fn offers(end: &PageEnd) -> PageOffer {
    match end {
        PageEnd::EndedBy(_) => PageOffer::Close,
        // The session has as many as it may.
        PageEnd::NotRun(_) => PageOffer::TryAgain,
        PageEnd::Page(end) => match end {
            PluginPageEnd::PartiesEnded(_) => PageOffer::OpenAnyway,
            PluginPageEnd::Updated => PageOffer::OpenIt,
            // It would be the same the next time.
            PluginPageEnd::Part(error) if error.is_final() => PageOffer::Nothing,
            PluginPageEnd::TooMany
            | PluginPageEnd::Busy
            | PluginPageEnd::Part(_)
            | PluginPageEnd::Code(CodeFault::Busy | CodeFault::NoRoom) => PageOffer::TryAgain,
            PluginPageEnd::Code(_) | PluginPageEnd::NotOnThisComputer | PluginPageEnd::NoPage => {
                PageOffer::Nothing
            }
            PluginPageEnd::Closed
            | PluginPageEnd::Left(_)
            | PluginPageEnd::NotFound
            | PluginPageEnd::NotAllowed
            | PluginPageEnd::ActivityEnded
            | PluginPageEnd::PluginEnded => PageOffer::Close,
            // It hung, or one of the three that have a part in it broke a rule.
            _ => PageOffer::OpenAgain,
        },
    }
}

fn notice(page: &OpenPage, end: &PageEnd, party: &str) -> PageNotice {
    let names = &page.of.names;
    let name = &names.activity;
    let failed = |text: &str| (msg::activities_page_failed_title(name), text.to_owned());
    let over = || (msg::activities_page_over_title(name), String::new());
    let fault = || {
        let title = msg::activities_page_fault_title(name);
        (title, msg::activities_page_fault_text().to_owned())
    };
    let (title, text) = match end {
        PageEnd::EndedBy(who) => (
            msg::activities_page_ended_title(who, name),
            msg::activities_page_ended_text(&names.channel),
        ),
        PageEnd::NotRun(_) => failed(msg::activities_page_failed_room()),
        PageEnd::Page(end) => match end {
            PluginPageEnd::TooMany
            | PluginPageEnd::Busy
            | PluginPageEnd::Part(PartError::TooMany)
            | PluginPageEnd::Code(CodeFault::Busy | CodeFault::NoRoom) => {
                failed(msg::activities_page_failed_room())
            }
            PluginPageEnd::Part(error) if error.is_final() => {
                failed(msg::activities_page_failed_here())
            }
            PluginPageEnd::Part(_) => failed(&msg::activities_page_failed_sent(party)),
            PluginPageEnd::Code(_) | PluginPageEnd::NotOnThisComputer | PluginPageEnd::NoPage => {
                failed(msg::activities_page_failed_here())
            }
            PluginPageEnd::NoAnswer | PluginPageEnd::GaveUp => (
                msg::activities_page_silent_title(name),
                msg::activities_page_silent_text().to_owned(),
            ),
            PluginPageEnd::Updated => (
                msg::activities_page_updated_title(name),
                msg::activities_page_updated_text(party),
            ),
            PluginPageEnd::NotAllowed => (
                msg::activities_page_denied_title().to_owned(),
                String::new(),
            ),
            PluginPageEnd::PartiesEnded(unexpected) => {
                let during = match unexpected.during {
                    CodeStage::GettingReady => msg::activity_ended_ready(name),
                    CodeStage::Open => msg::activity_ended_open(name),
                };
                (msg::activity_ended_title(name), during)
            }
            PluginPageEnd::Closed
            | PluginPageEnd::Left(_)
            | PluginPageEnd::NotFound
            | PluginPageEnd::ActivityEnded
            | PluginPageEnd::PluginEnded => over(),
            _ => fault(),
        },
    };
    PageNotice {
        title,
        text,
        offers: offers(end),
    }
}
