//! The lines of the activities and the menu "Activities". Their pages are in
//! [`activity_page`].
//!
//! A start is asked for once: until the party answered, another press of the
//! same button does nothing. The party says that the activity began before it
//! answers, so its row goes from "Starting" to the activity by itself. What is
//! refused stands in the row, in words chosen by the kind of the refusal;
//! where the menu is not open any more a notice says it instead.

use parties_core::RequestError;
use parties_proto::v2;

use super::super::effect::{ActivityEnd, ActivityStartAsk, Effect, PluginAsk, PluginCall};
use super::super::limits::TOAST_LIFETIME;
use super::super::project::activities::{
    activity_name, asks_before_end, can_start, may_end, offers_activities, people_there,
    room_on_show, runs_in,
};
use super::super::source::{PartyData, SessionKey, SessionSource, Sources};
use super::super::text;
use super::super::view::{NotAsked, Press, StartFailure, StartPlace, ViewState};
use super::activity_page;
use crate::commands::ActivityCommand;
use crate::model::{ActivityRef, Confirm, ConfirmAction, PartyId, Prompt, RoomId, ToastKind};
use crate::msg;

#[cfg(test)]
mod tests;

pub(super) fn route(
    view: &mut ViewState,
    sources: &Sources,
    command: ActivityCommand,
    now_ms: i64,
) -> Vec<Effect> {
    match command {
        ActivityCommand::OpenMenu => {
            view.close_menus();
            let shown = room_on_show(view, sources);
            let shown = shown.filter(|(_, session, room)| offers_activities(&session.data, *room));
            view.activities.menu = shown.map(|(party, _, room)| (party, room));
            Vec::new()
        }
        ActivityCommand::Start {
            party: PartyId(party),
            room: RoomId(room),
            plugin,
        } => start(view, sources, (party, room), plugin, now_ms),
        ActivityCommand::OpenLineMenu(activity) => {
            view.close_menus();
            let is_in_front = view.front == Some(activity.party.0);
            let found = find_to_end(sources, activity, now_ms).filter(|_| is_in_front);
            view.activities.line_menu = found.map(|_| activity);
            Vec::new()
        }
        ActivityCommand::End(activity) => end(view, sources, activity, now_ms),
        ActivityCommand::Open(activity) => activity_page::open(view, sources, activity, now_ms),
        ActivityCommand::OpenPageMenu(page) => {
            view.close_menus();
            let is_open = view.activities.pages.named(page).is_some();
            view.activities.page_menu = is_open.then_some(page);
            Vec::new()
        }
        ActivityCommand::Close(page) => {
            activity_page::close(view, page);
            Vec::new()
        }
        ActivityCommand::OpenAgain { page, anyway } => {
            activity_page::open_again(view, sources, (page, anyway), now_ms);
            Vec::new()
        }
        // It went to the page before it came here: nothing of the window
        // changes with it.
        ActivityCommand::Act { .. } => Vec::new(),
    }
}

fn call(session: SessionKey, call: PluginCall) -> Vec<Effect> {
    vec![Effect::Plugins(Box::new(PluginAsk { session, call }))]
}

fn start(
    view: &mut ViewState,
    sources: &Sources,
    (party, room): (u64, u64),
    plugin: String,
    now_ms: i64,
) -> Vec<Effect> {
    let Some(session) = sources.session_of(party) else {
        return Vec::new();
    };
    let data = &session.data;
    if !can_start(data, room, &plugin, now_ms) {
        return Vec::new();
    }
    let place = StartPlace {
        session: session.key,
        room,
        plugin: &plugin,
    };
    let before = runs_in(data, room).map(|activity| activity.id).collect();
    match view.activities.begin(place, before) {
        Ok(number) => {
            view.pressed(Press::Start(number));
            let ask = ActivityStartAsk {
                number,
                party,
                room,
                name: activity_name(data, &plugin),
                plugin,
            };
            call(session.key, PluginCall::StartActivity(ask))
        }
        Err(NotAsked::UnderWay) => Vec::new(),
        Err(NotAsked::TooMany) => {
            view.failed(msg::too_busy(), now_ms);
            Vec::new()
        }
    }
}

/// An activity the user may end, and the session of its party.
fn find_to_end(
    sources: &Sources,
    activity: ActivityRef,
    now_ms: i64,
) -> Option<(&SessionSource, &v2::Activity)> {
    let session = sources.session_of(activity.party.0)?;
    let found = session.data.plugins.activities.get(activity.id)?;
    may_end(&session.data, found, now_ms).then_some((session, found))
}

/// "End for everybody": at once for what may play sound, and where nobody but
/// the user is in the channel.
fn end(view: &mut ViewState, sources: &Sources, activity: ActivityRef, now_ms: i64) -> Vec<Effect> {
    let Some((session, found)) = find_to_end(sources, activity, now_ms) else {
        return Vec::new();
    };
    if !asks_before_end(&session.data, found) {
        return end_now(view, sources, activity, now_ms);
    }
    if view.front == Some(activity.party.0) {
        let has_page = has_page(view, session.key, activity);
        view.prompt = Some(confirm_end(&session.data, activity, (found, has_page)));
    }
    Vec::new()
}

/// Whether the user has the page of an activity open.
fn has_page(view: &ViewState, session: SessionKey, activity: ActivityRef) -> bool {
    let page = view.activities.pages.open();
    page.is_some_and(|page| page.of.activity == activity && page.of.session == session)
}

/// The question before the end of an activity, in the words of now. Who has its
/// page open is told how to leave alone.
fn confirm_end(
    data: &PartyData,
    activity: ActivityRef,
    (found, has_page): (&v2::Activity, bool),
) -> Prompt {
    let people = people_there(data, found.channel_id);
    let channel = data.channels.get(found.channel_id);
    let channel = channel.map_or("", |channel| channel.name.as_str());
    let mut body = msg::activities_end_body(people, channel);
    if has_page {
        body.push(' ');
        body.push_str(msg::activities_end_alone());
    }
    Prompt::Confirm(Confirm {
        action: ConfirmAction::EndActivity(activity),
        title: msg::activities_end_title(&activity_name(data, &found.plugin_id)),
        body,
        accept: msg::activities_end().to_owned(),
    })
}

/// Asks the party to end an activity, unless it was asked already.
pub(super) fn end_now(
    view: &mut ViewState,
    sources: &Sources,
    activity: ActivityRef,
    now_ms: i64,
) -> Vec<Effect> {
    let Some((session, found)) = find_to_end(sources, activity, now_ms) else {
        return Vec::new();
    };
    view.pressed(Press::AgainstPage(session.key, activity));
    match view.activities.begin_end(session.key, found.id) {
        Ok(()) => {
            let end = ActivityEnd {
                activity: found.id,
                name: activity_name(&session.data, &found.plugin_id),
            };
            call(session.key, PluginCall::EndActivity(end))
        }
        Err(NotAsked::UnderWay) => Vec::new(),
        Err(NotAsked::TooMany) => {
            view.failed(msg::too_busy(), now_ms);
            Vec::new()
        }
    }
}

/// What the row of an activity says that did not start. Nothing where another
/// was first: that one has a row of its own by now, or is over already, and
/// then it can be started.
fn why_not_started(error: &RequestError) -> Option<&'static str> {
    let why = match error {
        RequestError::Conflict { .. } => return None,
        RequestError::PermissionDenied { .. } => msg::activities_failed_denied(),
        RequestError::NotFound { .. }
        | RequestError::Invalid { .. }
        | RequestError::Unsupported => msg::activities_failed_gone(),
        RequestError::FailedPrecondition { .. } => msg::activities_failed_not_in_room(),
        RequestError::LimitExceeded { .. } => msg::activities_failed_full(),
        RequestError::RateLimited { .. } => msg::activities_failed_rate(),
        RequestError::NotConnected | RequestError::Disconnected | RequestError::NoSuchSession => {
            msg::activities_failed_lost()
        }
        RequestError::TimedOut => msg::activities_failed_silent(),
        _ => msg::activities_failed(),
    };
    Some(why)
}

/// When the party takes another start, where it said so. The row says it as
/// long as a notice would: it is to be read.
fn until(error: &RequestError, now_ms: i64) -> Option<i64> {
    let RequestError::RateLimited { retry_after, .. } = error else {
        return None;
    };
    let wait = (*retry_after).max(TOAST_LIFETIME).as_millis();
    Some(now_ms.saturating_add(i64::try_from(wait).unwrap_or(i64::MAX)))
}

/// Whether what the row of a failed start says can still be so: the user could
/// start it, and nothing ended since that took the room.
fn is_still_so(
    data: &PartyData,
    place: StartPlace<'_>,
    failure: &StartFailure,
    now_ms: i64,
) -> bool {
    let activities = &data.plugins.activities;
    let ended = failure.took_room.iter().any(|id| !activities.contains(*id));
    let is_over = failure.until_ms.is_some_and(|until| until <= now_ms);
    !ended && !is_over && can_start(data, place.room, place.plugin, now_ms)
}

/// The party answered a start.
pub(super) fn started(
    view: &mut ViewState,
    sources: &Sources,
    ask: &ActivityStartAsk,
    result: Result<(), RequestError>,
    now_ms: i64,
) {
    let menu = (ask.party, ask.room);
    match result {
        Err(error) if view.activities.menu == Some(menu) => {
            let Some(why) = why_not_started(&error) else {
                view.activities.end_start(ask.number);
                return;
            };
            let is_full = matches!(error, RequestError::LimitExceeded { .. });
            let session = sources.session_of(ask.party).filter(|_| is_full);
            let activities = session.map(|session| session.data.plugins.activities.ids());
            let failure = StartFailure {
                words: why.to_owned(),
                took_room: activities.into_iter().flatten().collect(),
                until_ms: until(&error, now_ms),
            };
            view.activities.start_failed(ask.number, failure);
        }
        result => {
            // The activity is here before the answer, and maybe in this turn.
            activity_page::begun(view, sources, now_ms);
            let is_waited_for = view.activities.end_start(ask.number);
            if let Some(error) = result.err().filter(|_| is_waited_for) {
                let failed = msg::failed_start_activity(&ask.name);
                view.failed(text::refused(&failed, &error), now_ms);
            }
        }
    }
}

/// The party answered an end. That it is over already is what was wanted.
pub(super) fn ended(
    view: &mut ViewState,
    session: SessionKey,
    end: &ActivityEnd,
    result: Result<(), RequestError>,
    now_ms: i64,
) {
    let is_waited_for = view.activities.end_answered(session, end.activity);
    match result {
        Ok(()) | Err(RequestError::NotFound { .. }) => {}
        Err(_) if !is_waited_for => {}
        Err(error) => {
            let failed = msg::failed_end_activity(&end.name);
            view.failed(text::refused(&failed, &error), now_ms);
        }
    }
}

/// A member ended an activity for everybody. Said to whoever is in its channel
/// and to who started it, unless it was the user.
pub(super) fn ended_by(
    view: &mut ViewState,
    sources: &Sources,
    session: SessionKey,
    (activity, by): (&v2::Activity, u64),
    now_ms: i64,
) {
    if activity_page::ended_by(view, sources, session, (activity, by)) {
        return;
    }
    let mut sessions = sources.sessions.iter();
    let Some(data) = sessions
        .find(|open| open.key == session)
        .map(|open| &open.data)
    else {
        return;
    };
    let concerns =
        data.own_room() == Some(activity.channel_id) || activity.started_by == data.user_id;
    let channel = data.channels.get(activity.channel_id);
    let Some(channel) = channel.filter(|_| concerns && by != data.user_id) else {
        return;
    };
    let who = data.member_name(by);
    let name = activity_name(data, &activity.plugin_id);
    let said = msg::activities_ended_by(who, &name, &channel.name);
    view.toast(ToastKind::Member(data.avatar(by, who)), said, now_ms);
}

/// What the menus and the question need after every turn. The menus go with
/// what they hang from, a start ends with its activity and with its session,
/// one that failed with its reason, and the question with the right to answer
/// it.
pub(super) fn upkeep(view: &mut ViewState, sources: &Sources, now_ms: i64) {
    let shown = room_on_show(view, sources);
    let shown = shown.filter(|(_, session, room)| offers_activities(&session.data, *room));
    let shown = shown.map(|(party, _, room)| (party, room));
    view.activities.menu = view.activities.menu.filter(|menu| shown == Some(*menu));
    let line_menu = view.activities.line_menu.filter(|activity| {
        view.front == Some(activity.party.0) && find_to_end(sources, *activity, now_ms).is_some()
    });
    view.activities.line_menu = line_menu;

    activity_page::upkeep(view, sources, now_ms);
    view.activities.keep_starts(|start| {
        let (place, mut sessions) = (start.place(), sources.sessions.iter());
        let session = sessions.find(|session| session.key == place.session);
        let holds = |failure| {
            session.is_some_and(|session| is_still_so(&session.data, place, failure, now_ms))
        };
        start.failed().is_none_or(holds)
    });
    let is_there = |key| sources.sessions.iter().any(|session| session.key == key);
    view.activities.keep_ends(is_there);
    question_upkeep(view, sources, now_ms);
}

/// The question says who is there now, and is closed when there is nothing to
/// end any more. Nobody else there does not close it: it is under a finger.
fn question_upkeep(view: &mut ViewState, sources: &Sources, now_ms: i64) {
    let Some(Prompt::Confirm(Confirm {
        action: ConfirmAction::EndActivity(activity),
        ..
    })) = &view.prompt
    else {
        return;
    };
    let found = find_to_end(sources, *activity, now_ms);
    let activity = *activity;
    view.prompt = found.map(|(session, found)| {
        let has_page = has_page(view, session.key, activity);
        confirm_end(&session.data, activity, (found, has_page))
    });
}
