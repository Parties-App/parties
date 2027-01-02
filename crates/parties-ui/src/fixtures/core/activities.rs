//! The activities in the fixture core: a start stays under way, for no party
//! answers, and an end is done at once.

use super::menus::close_menus;
use crate::{
    commands::ActivityCommand,
    fixtures::activities::{activity_rows, end_question, menu},
    model::{ActivityRef, ActivityStanding, Confirm, ConfirmAction, Prompt, ShellState},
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
    }
}

/// "End for everybody" in the question.
pub(super) fn accept(state: &mut ShellState) {
    if let Some(Prompt::Confirm(Confirm {
        action: ConfirmAction::EndActivity(activity),
        ..
    })) = &state.prompt
    {
        let activity = *activity;
        state.prompt = None;
        end(state, activity);
    }
}

fn end(state: &mut ShellState, activity: ActivityRef) {
    for room in &mut state.activities.rooms {
        room.lines.retain(|line| line.activity != activity);
    }
    state.activities.rooms.retain(|room| !room.lines.is_empty());
}
