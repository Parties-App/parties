//! What plugins run in the voice channels, and the page of one, for `--open`.

use parties_ui::{
    Command, ShellModel,
    commands::ActivityCommand,
    fixtures::{
        MIXED,
        activities::pages::{
            glass_activity_page, glass_activity_page_and_strip, glass_activity_page_beside,
            glass_activity_trust, page_stands,
        },
        activities::{
            POKER, activity_rows, activity_rows_of_every_kind, glass_activities,
            glass_activity_end, glass_activity_menu, many_activity_rows,
        },
        canvas_pictures,
        plugin_pages::{music_queue, poker_session},
    },
    model::PageStands,
};

/// Opens what `name` says about the activities. Nothing if there is no such
/// thing.
pub fn open(model: &ShellModel, name: &str) -> Option<()> {
    let pictures = super::pictures();
    let state = match name {
        "activities" | "activities-line-menu" => glass_activities(&pictures),
        "activities-menu" => glass_activity_menu(&pictures, activity_rows()),
        "activities-kinds" => glass_activity_menu(&pictures, activity_rows_of_every_kind()),
        "activities-many" => glass_activity_menu(&pictures, many_activity_rows()),
        "activities-end" => glass_activity_end(&pictures),
        "activities-trust" => glass_activity_trust(&pictures, "Example Games"),
        // As long as the name of a maker can be.
        "activities-trust-long" => {
            glass_activity_trust(&pictures, &"Example Games ".repeat(5)[..64])
        }
        _ => return open_page(model, name.strip_prefix("activity-page-")?),
    };
    model.apply(state);
    if name == "activities-line-menu" {
        model.dispatch(Command::Activities(ActivityCommand::OpenLineMenu(POKER)));
    }
    Some(())
}

/// The page of an activity in the middle of the room: `<width>`, as wide as its
/// place is, with `strip-` before it over the tiles of two streams, with
/// `beside-<n>-` beside so many that are watched, with `screen-` on the whole screen and
/// with `music-` another page, or what its frame says, as `ready`.
fn open_page(model: &ShellModel, name: &str) -> Option<()> {
    let pictures = super::pictures();
    let width = |text: &str| text.parse::<f32>().ok();
    let said = page_stands().into_iter().find(|(said, _)| *said == name);
    let page = |stands| glass_activity_page(&pictures, stands);
    let (state, board) = if let Some((_, stands)) = said {
        (page(stands), poker_session(686.0, false).1)
    } else if let Some(wide) = name.strip_prefix("strip-") {
        let state = glass_activity_page_and_strip(&pictures, 2);
        (state, poker_session(width(wide)?, false).1)
    } else if let Some((watched, wide)) =
        (name.strip_prefix("beside-")).and_then(|beside| beside.split_once('-'))
    {
        let state = glass_activity_page_beside(&pictures, (3, watched.parse().ok()?));
        (state, poker_session(width(wide)?, false).1)
    } else if let Some(wide) = name.strip_prefix("screen-") {
        let mut state = glass_activity_page_beside(&pictures, (3, 1));
        state.activities.page.as_mut()?.full_screen = true;
        (state, poker_session(width(wide)?, false).1)
    } else if let Some(wide) = name.strip_prefix("music-") {
        (page(PageStands::Open), music_queue(width(wide)?, false).1)
    } else {
        (page(PageStands::Open), poker_session(width(name)?, false).1)
    };
    let number = state.activities.page.as_ref()?.number;
    let pictures = canvas_pictures(&state, &MIXED[..1]);
    model.apply(state);
    model.set_stream_surfaces(pictures);
    model.set_page_board(Some((number, board)));
    Some(())
}
