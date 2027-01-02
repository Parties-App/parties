//! What plugins run in the voice channels, for `--open`.

use parties_ui::{
    Command, ShellModel,
    commands::ActivityCommand,
    fixtures::activities::{
        POKER, activity_rows, activity_rows_of_every_kind, glass_activities, glass_activity_end,
        glass_activity_menu, many_activity_rows,
    },
};

/// Opens what `name` says about the activities. Whether there is such a thing.
pub fn open(model: &ShellModel, name: &str) -> bool {
    let pictures = super::pictures();
    let state = match name {
        "activities" | "activities-line-menu" => glass_activities(&pictures),
        "activities-menu" => glass_activity_menu(&pictures, activity_rows()),
        "activities-kinds" => glass_activity_menu(&pictures, activity_rows_of_every_kind()),
        "activities-many" => glass_activity_menu(&pictures, many_activity_rows()),
        "activities-end" => glass_activity_end(&pictures),
        _ => return false,
    };
    model.apply(state);
    if name == "activities-line-menu" {
        model.dispatch(Command::Activities(ActivityCommand::OpenLineMenu(POKER)));
    }
    true
}
