//! The activities in the voice rooms, with what opens over them.

use parties_ui::{
    Command,
    commands::ActivityCommand,
    fixtures::{
        Pictures,
        activities::{
            POKER, activity_rows, activity_rows_of_every_kind, glass_activities,
            glass_activity_end, glass_activity_menu, many_activity_rows,
        },
    },
};

use super::{Screen, long, opened, screen};

pub(super) fn screens() -> Vec<Screen> {
    let none = Pictures::none();
    let menu = |rows| glass_activity_menu(&none, rows);
    let line_menu = || {
        let open = Command::Activities(ActivityCommand::OpenLineMenu(POKER));
        opened("activities, of a line", glass_activities(&none), [open])
    };
    vec![
        screen("activities", glass_activities(&none)),
        screen("activities, the menu", menu(activity_rows())),
        screen(
            "activities, every kind",
            menu(activity_rows_of_every_kind()),
        ),
        screen("activities, many", menu(many_activity_rows())),
        screen("activities, the end", glass_activity_end(&none)),
        line_menu(),
        long(screen("activities", glass_activities(&none))),
        long(screen(
            "activities, every kind",
            menu(activity_rows_of_every_kind()),
        )),
        long(line_menu()),
    ]
}
