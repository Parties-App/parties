//! The page of an activity in the middle of the voice room, in every way its
//! frame stands, and the question before the first page of a plugin.

use super::{
    super::{Pictures, ROOM_GENERAL, glass_strip, watched_stream},
    POKER, glass_activities, open_page,
};
use crate::{
    model::{
        ActivityPage, ActivityRef, Confirm, PageNotice, PageOffer, PageStands, Prompt, ShellState,
    },
    msg,
};

/// What the activity of these pages is called, and its party.
const NAME: &str = "Poker";
const PARTY: &str = "Night Shift";

/// The voice room with the page of Poker in its middle, and no stream.
pub fn glass_activity_page(pictures: &Pictures, stands: PageStands) -> ShellState {
    let mut state = glass_activities(pictures);
    state
        .voice_rooms
        .iter_mut()
        .for_each(|room| room.streams.clear());
    with_page(state, stands)
}

/// The same while `streams` are shared there: their tiles lie under the page.
pub fn glass_activity_page_and_strip(pictures: &Pictures, streams: usize) -> ShellState {
    let mut state = glass_strip(pictures, streams, 2);
    state.watching.streams.clear();
    state.activities = glass_activities(pictures).activities;
    with_page(state, PageStands::Open)
}

/// The page beside `watched` of the `streams` that are shared there.
pub fn glass_activity_page_beside(
    pictures: &Pictures,
    (streams, watched): (usize, usize),
) -> ShellState {
    let mut state = glass_strip(pictures, streams, 2);
    let mut rooms = state.voice_rooms.iter();
    let shared = rooms.find(|room| room.id == ROOM_GENERAL);
    let shared = shared.map(|room| room.streams.iter().take(watched));
    let views = shared.into_iter().flatten();
    state.watching.streams = views
        .map(|stream| watched_stream(stream.owner, stream.source))
        .collect();
    state.activities = glass_activities(pictures).activities;
    with_page(state, PageStands::Open)
}

fn with_page(mut state: ShellState, stands: PageStands) -> ShellState {
    // What can only be closed is over for everybody, or for this user alone.
    let denied = msg::activities_page_denied_title();
    let is_gone = matches!(
        &stands,
        PageStands::Over(notice) if notice.offers == PageOffer::Close && notice.title != denied
    );
    let is_over = matches!(&stands, PageStands::Over(_));
    let page = open_page(&state, POKER).map(|page| ActivityPage {
        can_end: page.can_end && !is_gone,
        stands,
        ..page
    });
    for room in &mut state.activities.rooms {
        for line in &mut room.lines {
            line.is_open = room.room == ROOM_GENERAL && line.activity == POKER && !is_over;
        }
    }
    state.activities.page = page;
    state
}

/// The voice room with the question before the first page of a plugin that
/// `maker` made.
pub fn glass_activity_trust(pictures: &Pictures, maker: &str) -> ShellState {
    let mut state = glass_activities(pictures);
    state.prompt = Some(trust_question(POKER, maker));
    state
}

pub(super) fn trust_question(activity: ActivityRef, maker: &str) -> Prompt {
    Prompt::Confirm(Confirm::open_activity(activity, (NAME, PARTY), maker))
}

/// Everything the frame says in the place of a page, each by a short name.
pub fn page_stands() -> Vec<(&'static str, PageStands)> {
    let over = |title: String, text: &str, offers| {
        PageStands::Over(PageNotice {
            title,
            text: text.to_owned(),
            offers,
        })
    };
    let failed = |text: &str, offers| over(msg::activities_page_failed_title(NAME), text, offers);
    let ready = |done, waits| PageStands::GettingReady { done, waits };
    vec![
        ("opening", PageStands::Opening),
        ("ready", ready(42, false)),
        ("waits", ready(70, true)),
        ("starts-again", PageStands::StartingAgain),
        ("lost", PageStands::Lost),
        (
            "not-sent",
            failed(
                &msg::activities_page_failed_sent(PARTY),
                PageOffer::TryAgain,
            ),
        ),
        (
            "no-room",
            failed(msg::activities_page_failed_room(), PageOffer::TryAgain),
        ),
        (
            "not-here",
            failed(msg::activities_page_failed_here(), PageOffer::Nothing),
        ),
        (
            "silent",
            over(
                msg::activities_page_silent_title(NAME),
                msg::activities_page_silent_text(),
                PageOffer::OpenAgain,
            ),
        ),
        (
            "fault",
            over(
                msg::activities_page_fault_title(NAME),
                msg::activities_page_fault_text(),
                PageOffer::OpenAgain,
            ),
        ),
        (
            "updated",
            over(
                msg::activities_page_updated_title(NAME),
                &msg::activities_page_updated_text(PARTY),
                PageOffer::OpenIt,
            ),
        ),
        (
            "ended",
            over(
                msg::activities_page_ended_title("Sara", NAME),
                &msg::activities_page_ended_text("General"),
                PageOffer::Close,
            ),
        ),
        (
            "over",
            over(msg::activities_page_over_title(NAME), "", PageOffer::Close),
        ),
        (
            "denied",
            over(
                msg::activities_page_denied_title().to_owned(),
                "",
                PageOffer::Close,
            ),
        ),
        (
            "again",
            over(
                msg::activity_ended_title(NAME),
                &msg::activity_ended_open(NAME),
                PageOffer::OpenAnyway,
            ),
        ),
    ]
}
