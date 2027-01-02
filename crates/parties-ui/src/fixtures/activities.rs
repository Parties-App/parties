//! What plugins run in the voice rooms of the party of the fixtures, and the
//! menu "Activities" with a row in each way a row stands.

pub mod pages;

use super::{NIGHT_SHIFT, Pictures, ROOM_GENERAL, ROOM_LATE_NIGHT, glass_room};
use crate::{
    model::{
        Activities, ActivityLine, ActivityMenu, ActivityPage, ActivityRef, ActivityRow,
        ActivityStanding, Confirm, ConfirmAction, PageNumber, PageStands, Prompt, RoomActivities,
        RoomId, ShellState,
    },
    msg,
};

/// Poker in the room the user is in; they started it.
pub const POKER: ActivityRef = of_the_party(41);
/// Music in the same room, which somebody else started.
pub const MUSIC: ActivityRef = of_the_party(42);
/// Word Duel in a room the user is not in.
pub const WORD_DUEL: ActivityRef = of_the_party(43);

const fn of_the_party(id: u64) -> ActivityRef {
    ActivityRef {
        party: NIGHT_SHIFT,
        id,
    }
}

/// The voice room with two activities, and another room with one.
pub fn glass_activities(pictures: &Pictures) -> ShellState {
    let mut state = glass_room(pictures);
    state.activities = Activities {
        rooms: vec![
            room(
                (ROOM_GENERAL, "General"),
                vec![
                    line(POKER, "4 at the table, Nadia to play", true),
                    line(MUSIC, "Night Drive, 2:14 left", false),
                ],
            ),
            room(
                (ROOM_LATE_NIGHT, "Late night"),
                vec![line(WORD_DUEL, "Round 3 of 5", true)],
            ),
        ],
        offered: true,
        ..Activities::default()
    };
    state
}

/// The same with the menu open.
pub fn glass_activity_menu(pictures: &Pictures, rows: Vec<ActivityRow>) -> ShellState {
    let mut state = glass_activities(pictures);
    state.activities.menu = Some(menu(rows));
    state
}

/// The same with the question before Poker ends for everybody.
pub fn glass_activity_end(pictures: &Pictures) -> ShellState {
    let mut state = glass_activities(pictures);
    state.prompt = Some(end_question(POKER));
    state
}

pub(super) fn end_question(activity: ActivityRef) -> Prompt {
    Prompt::Confirm(Confirm {
        action: ConfirmAction::EndActivity(activity),
        title: msg::activities_end_title("Poker"),
        body: msg::activities_end_body(5, "General"),
        accept: msg::activities_end().to_owned(),
    })
}

pub(super) fn menu(rows: Vec<ActivityRow>) -> ActivityMenu {
    ActivityMenu {
        party: NIGHT_SHIFT,
        room: ROOM_GENERAL,
        name: "General".to_owned(),
        rows,
    }
}

/// What runs, and what can be started.
pub fn activity_rows() -> Vec<ActivityRow> {
    vec![
        runs(
            MUSIC,
            "Music",
            &msg::activities_started_by_status("Sara", "Night Drive, 2:14 left"),
        ),
        runs(
            POKER,
            "Poker",
            &msg::activities_started_by_status("tuxick", "4 at the table, Nadia to play"),
        ),
        row(
            "Quiz Night",
            "Questions for everybody",
            ActivityStanding::CanStart,
        ),
        row(
            "Word Duel",
            "Who finds the longest word?",
            ActivityStanding::CanStart,
        ),
    ]
}

/// Every way a row stands that does not run.
pub fn activity_rows_of_every_kind() -> Vec<ActivityRow> {
    let mut rows = activity_rows();
    rows.truncate(1);
    rows.extend([
        row(
            "Checkers",
            "The old game for two",
            ActivityStanding::CanStart,
        ),
        row(
            "Poker",
            msg::activities_starting(),
            ActivityStanding::Starting,
        ),
        row(
            "Quiz Night",
            msg::activities_failed(),
            ActivityStanding::Failed,
        ),
        row(
            "Radio",
            msg::activities_muted(),
            ActivityStanding::CannotStart,
        ),
        row(
            "Word Duel",
            msg::activities_may_join(),
            ActivityStanding::CannotStart,
        ),
    ]);
    rows
}

/// As many rows as a party has plugins.
pub fn many_activity_rows() -> Vec<ActivityRow> {
    let more = (1..=30).map(|number| {
        row(
            &format!("Game {number:02}"),
            "One of many",
            ActivityStanding::CanStart,
        )
    });
    activity_rows().into_iter().take(2).chain(more).collect()
}

/// The page of this activity, open in the middle of the room.
pub fn open_page(state: &ShellState, activity: ActivityRef) -> Option<ActivityPage> {
    let before = state.activities.page.as_ref();
    let number = before.map_or(0, |page| page.number.0);
    let (room, line) = state.activities.line(activity)?;
    let rows = activity_rows();
    let row = rows.iter().find(|row| row.activity == Some(activity.id));
    Some(ActivityPage {
        number: PageNumber(number + 1),
        activity,
        room: room.room,
        name: row.map_or_else(|| line.text.clone(), |row| row.name.clone()),
        picture: None,
        started_by: "tuxick".to_owned(),
        can_end: line.can_end,
        on_canvas: true,
        opened_last: true,
        full_screen: false,
        stands: PageStands::Open,
    })
}

fn room((room, name): (RoomId, &str), lines: Vec<ActivityLine>) -> RoomActivities {
    RoomActivities {
        room,
        name: name.to_owned(),
        lines,
    }
}

pub fn line(activity: ActivityRef, text: &str, can_end: bool) -> ActivityLine {
    ActivityLine {
        activity,
        picture: None,
        text: text.to_owned(),
        can_end,
        can_open: true,
        is_open: false,
    }
}

fn runs(activity: ActivityRef, name: &str, line: &str) -> ActivityRow {
    ActivityRow {
        activity: Some(activity.id),
        ..row(name, line, ActivityStanding::Runs)
    }
}

pub fn row(name: &str, line: &str, standing: ActivityStanding) -> ActivityRow {
    ActivityRow {
        plugin: format!("org.example.{}", name.to_lowercase().replace(' ', "-")),
        activity: None,
        name: name.to_owned(),
        picture: None,
        line: line.to_owned(),
        standing,
        can_open: standing == ActivityStanding::Runs,
    }
}
