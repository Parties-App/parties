//! The activities in the fixture core: a start stays under way, for no party
//! answers, and an end is done at once.

use super::menus::close_menus;
use crate::{
    commands::ActivityCommand,
    fixtures::activities::{activity_rows, end_question, menu, open_page},
    model::{
        ActivityPage, ActivityRef, ActivityStanding, CenterView, Confirm, ConfirmAction,
        PageNumber, PageStands, Prompt, ShellState,
    },
    msg,
};

pub(super) fn handle(state: &mut ShellState, command: ActivityCommand) {
    match command {
        ActivityCommand::OpenMenu => {
            close_menus(state);
            let activities = &mut state.activities;
            let running = activities.rooms.iter().flat_map(|room| &room.lines);
            let running: Vec<u64> = running.map(|line| line.activity.id).collect();
            let mut rows = activity_rows();
            rows.retain(|row| row.activity.is_none_or(|id| running.contains(&id)));
            activities.menu = activities.offered.then(|| menu(rows));
        }
        ActivityCommand::Start { plugin, .. } => {
            let menu = state.activities.menu.iter_mut();
            let rows = menu.flat_map(|menu| &mut menu.rows);
            for row in rows.filter(|row| row.plugin == plugin && row.standing.starts()) {
                row.standing = ActivityStanding::Starting;
                msg::activities_starting().clone_into(&mut row.line);
            }
        }
        ActivityCommand::OpenLineMenu(activity) => {
            close_menus(state);
            let line = state.activities.line(activity);
            let can_end = line.is_some_and(|(_, line)| line.can_end);
            state.activities.line_menu = can_end.then_some(activity);
        }
        ActivityCommand::End(activity) => state.prompt = Some(end_question(activity)),
        ActivityCommand::Open(activity) => {
            close_menus(state);
            let opened = open_page(state, activity);
            show(state, opened);
        }
        ActivityCommand::OpenPageMenu(_) => {
            close_menus(state);
            state.activities.page_menu = state.activities.page.is_some();
        }
        ActivityCommand::Close(page) => {
            if state
                .activities
                .page
                .as_ref()
                .is_some_and(|it| it.number == page)
            {
                show(state, None);
            }
        }
        ActivityCommand::OpenAgain { page, .. } => {
            let open = state.activities.page.clone();
            if let Some(open) = open.filter(|open| open.number == page) {
                let again = ActivityPage {
                    number: PageNumber(page.0 + 1),
                    stands: PageStands::Open,
                    ..open
                };
                show(state, Some(again));
            }
        }
        // No plugin runs here.
        ActivityCommand::Act { .. } => {}
    }
}

/// This page is on the canvas from now on, or none.
fn show(state: &mut ShellState, page: Option<ActivityPage>) {
    if page.is_some() {
        state.center = CenterView::Room;
    }
    let open = page.as_ref().map(|page| page.activity);
    let rooms = state.activities.rooms.iter_mut();
    for line in rooms.flat_map(|room| &mut room.lines) {
        line.is_open = open == Some(line.activity);
    }
    state.activities.page = page;
    state.watching.full_screen = None;
}

/// The page with this number has the whole screen, and was opened last.
pub(super) fn fill_screen(state: &mut ShellState, number: PageNumber) {
    let page = state.activities.page.as_mut();
    let can_fill = |page: &&mut ActivityPage| {
        page.number == number && page.on_canvas && !matches!(page.stands, PageStands::Over(_))
    };
    if let Some(page) = page.filter(can_fill) {
        (page.full_screen, page.opened_last) = (true, true);
        state.watching.full_screen = None;
        close_menus(state);
    }
}

pub(super) fn leave_screen(state: &mut ShellState) {
    if let Some(page) = &mut state.activities.page {
        page.full_screen = false;
    }
}

/// The user pressed a stream: it was opened after the page.
pub(super) fn stream_opened(state: &mut ShellState) {
    if let Some(page) = &mut state.activities.page {
        (page.full_screen, page.opened_last) = (false, false);
    }
}

/// A page goes from the middle of the room into its line.
pub(super) fn put_away(state: &mut ShellState) {
    if let Some(page) = &mut state.activities.page {
        (page.full_screen, page.on_canvas) = (false, false);
    }
}

/// "End for everybody" and "Open" in their questions.
pub(super) fn accept(state: &mut ShellState) {
    if let Some(Prompt::Confirm(Confirm { action, .. })) = &state.prompt {
        match *action {
            ConfirmAction::EndActivity(activity) => {
                state.prompt = None;
                end(state, activity);
            }
            ConfirmAction::OpenActivity(activity) => {
                state.prompt = None;
                let opened = open_page(state, activity);
                show(state, opened);
            }
            _ => {}
        }
    }
}

fn end(state: &mut ShellState, activity: ActivityRef) {
    for room in &mut state.activities.rooms {
        room.lines.retain(|line| line.activity != activity);
    }
    state.activities.rooms.retain(|room| !room.lines.is_empty());
    state
        .activities
        .page
        .take_if(|page| page.activity == activity);
}
