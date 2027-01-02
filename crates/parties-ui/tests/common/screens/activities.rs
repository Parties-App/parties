//! The activities in the voice rooms, with what opens over them, and the page of
//! one with everything its frame says.

use parties_ui::{
    Command,
    commands::ActivityCommand,
    fixtures::{
        Pictures,
        activities::pages::{
            glass_activity_page, glass_activity_page_and_strip, glass_activity_page_beside,
            glass_activity_trust, page_stands,
        },
        activities::{
            POKER, activity_rows, activity_rows_of_every_kind, glass_activities,
            glass_activity_end, glass_activity_menu, many_activity_rows,
        },
    },
    model::PageStands,
};

use super::{Screen, long, opened, screen};

pub(super) fn screens() -> Vec<Screen> {
    let none = Pictures::none();
    let menu = |rows| glass_activity_menu(&none, rows);
    let line_menu = || {
        let open = Command::Activities(ActivityCommand::OpenLineMenu(POKER));
        opened("activities, of a line", glass_activities(&none), [open])
    };
    let trust = || {
        let maker = "Example Games ".repeat(5)[..64].to_owned();
        screen("activities, trust", glass_activity_trust(&none, &maker))
    };
    let page_menu = || {
        let state = glass_activity_page(&none, PageStands::Open);
        let page = state.activities.page.as_ref().expect("a page").number;
        let open = Command::Activities(ActivityCommand::OpenPageMenu(page));
        opened("activity page, its menu", state, [open])
    };
    let mut pages: Vec<Screen> = page_stands()
        .into_iter()
        .chain([("open", PageStands::Open)])
        .map(|(name, stands)| {
            let name = format!("activity page, {name}");
            screen(&name, glass_activity_page(&none, stands))
        })
        .collect();
    pages.extend([
        screen(
            "activity page, over streams",
            glass_activity_page_and_strip(&none, 2),
        ),
        // One picture: of several only one has its bar, and `keyboard.rs` knows
        // a control by its node. Several are in `page_beside_streams.rs`.
        screen(
            "activity page, beside a stream",
            glass_activity_page_beside(&none, (3, 1)),
        ),
        page_menu(),
        long(page_menu()),
        trust(),
        long(trust()),
    ]);
    pages.extend([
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
    ]);
    pages
}
