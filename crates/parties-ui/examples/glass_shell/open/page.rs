//! What stands in the place of the shell: the page of a plugin alone, and the
//! window of a stream that was popped out.

use lurq::{app::ctx::Ctx, components::Stack, node::Element};
use parties_ui::{
    PopOut, ShellModel,
    components::{
        plugin_page::{PageBoard, PluginPageView},
        pop_out::PopOutProps,
    },
    fixtures::plugin_pages::{board_of, moving, music_queue, poker_session, stepping, table},
    theme::Tokens,
};

use crate::capture::pair;

/// A page and the size of its place.
#[derive(Clone, PartialEq)]
pub struct Page {
    board: PageBoard,
    size: (u32, u32),
}

/// The page `--open page-music`, `page-poker`, `page-table`, `page-moving`,
/// `page-rings` or `page-wild<n>` names, as large as the window; or in a frame of its own there, as `page-music-340x404` says: a window of
/// the client is never as small as a page can be.
pub fn page(name: Option<&str>, window: Option<(u32, u32)>) -> Option<Page> {
    let name = name?.strip_prefix("page-")?;
    let (name, size) = match name.split_once('-') {
        Some((name, size)) => (name, pair(size, 'x')?),
        None => (name, window.unwrap_or((1440, 900))),
    };
    let board = match name {
        "music" => music_queue(size.0 as f32, false).1,
        "poker" => poker_session(size.0 as f32, false).1,
        "table" => table::dealing((size.0 as f32, size.1 as f32), false),
        "moving" => stepping("again", false, |step| moving::full_table(step as u32)),
        "rings" => board_of(&moving::shares(), false),
        _ => {
            let at: usize = name.strip_prefix("wild")?.parse().ok()?;
            board_of(&moving::wild(*moving::Wild::ALL.get(at)?, 1), false)
        }
    };
    Some(Page { board, size })
}

/// What the window shows in place of the shell, if it does.
pub fn instead(
    ctx: &mut Ctx,
    model: &ShellModel,
    page: Option<Page>,
    pop_out: bool,
) -> Option<Element> {
    if let Some(Page { board, size }) = page {
        ctx.provide_if_changed(Tokens::for_light(model.light()));
        let page = ctx.mount::<PluginPageView>(board);
        let frame = Stack::new().size(size.0 as f32, size.1 as f32).child(page);
        return Some(frame.into());
    }
    let stream = *model.popped_out().first().filter(|_| pop_out)?;
    Some(ctx.mount::<PopOut>(PopOutProps::plain(model.clone(), stream)))
}
