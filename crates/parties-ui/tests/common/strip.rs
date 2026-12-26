//! The strip under a stream that is watched, for the test files that look
//! at it.

use std::time::{Duration, Instant};

use lurq::app::events::ScrollPhase;
use lurq::layout::quad::QuadContent;
use lurq::node::color::Color;
use parties_ui::{
    components::stream_strip::SECOND_PRESS,
    fixtures::{self, Pictures},
    model::{RoomActivity, ShellState, StreamSource, UserId},
};

use super::Harness;

/// The strip in a window of 1440 with the members panel open.
pub const X: f32 = 304.0;
pub const WIDTH: f32 = 832.0;
pub const STREAM: f32 = 206.0;
pub const GAP: f32 = 12.0;
pub const STEP: f32 = STREAM + GAP;

/// The streams of the fixture, in the order of the strip.
pub const FIRST: &str = "strip-stream-2-screen";
pub const SECOND: &str = "strip-stream-4-screen";
pub const CAMERA: &str = "strip-stream-3-camera";

pub fn strip(streams: usize, people: usize) -> ShellState {
    fixtures::glass_strip(&Pictures::none(), streams, people)
}

/// The ids of the tiles of the strip, from the left.
pub fn tiles(shell: &mut Harness) -> Vec<String> {
    let mut ids: Vec<(String, f32)> = super::audit::nodes(&shell.tree)
        .into_iter()
        .filter_map(|node| node.id)
        .filter(|id| {
            let mut parts = id.split('-');
            parts.next() == Some("strip")
                && match parts.next() {
                    Some("stream") => parts.nth(1).is_some() && parts.next().is_none(),
                    Some("person") => parts.next().is_some() && parts.next().is_none(),
                    _ => false,
                }
        })
        .map(|id| {
            let x = shell.bounds(&id).0;
            (id, x)
        })
        .collect();
    ids.sort_by(|a, b| a.1.total_cmp(&b.1));
    ids.into_iter().map(|(id, _)| id).collect()
}

pub fn on_show(shell: &Harness) -> Option<(UserId, StreamSource)> {
    let view = shell.model.snapshot().watching.streams.into_iter().next()?;
    Some((view.owner, view.source))
}

pub fn change(shell: &mut Harness, change: impl FnOnce(&mut ShellState)) {
    let mut state = shell.model.snapshot();
    change(&mut state);
    shell.model.apply(state);
    shell.pass();
    shell.pass();
}

/// The member `user` does `activity` now.
pub fn does(shell: &mut Harness, user: u64, activity: RoomActivity) {
    change(shell, |state| {
        let members = &mut state.voice_rooms[0].members;
        let member = members.iter_mut().find(|member| member.user.0 == user);
        member.expect("in the room").activity = activity;
    });
}

pub fn wheel(shell: &mut Harness, (dx, dy): (f32, f32)) {
    let (x, y, width, height) = shell.bounds("stream-strip");
    let at = (x + width / 2.0, y + height / 2.0);
    shell.tree.mouse_move(at.0, at.1);
    shell.tree.scroll(at.0, at.1, dx, dy, ScrollPhase::Scroll);
    shell.pass();
    shell.pass();
}

/// Puts the keyboard on the element `id`, as Tab does.
pub fn focus(shell: &mut Harness, id: &str) {
    let name = shell.name(id);
    let mut element = shell
        .tree
        .get_element_by_id_mut(&name)
        .expect("the element");
    element.focus();
    shell.pass();
    shell.pass();
}

/// Whether the whole of the tile `id` can be seen.
pub fn whole(shell: &mut Harness, id: &str) -> bool {
    let (strip, tile) = (shell.bounds("stream-strip"), shell.bounds(id));
    tile.0 >= strip.0 - 0.5 && tile.0 + tile.2 <= strip.0 + strip.2 + 0.5
}

/// Whether a ring of the keyboard in `color` is drawn inside the edge of `id`.
pub fn ringed_in(shell: &mut Harness, id: &str, color: Color) -> bool {
    let (x, y, width, height) = shell.bounds(id);
    shell.quads().iter().any(|quad| {
        let border = quad.border.as_ref().and_then(|border| border.top.as_ref());
        border.is_some_and(|border| border.color == color)
            && quad.x >= x
            && quad.y >= y
            && quad.x + quad.width <= x + width
            && quad.y + quad.height <= y + height
    })
}

/// The point of the element `id`, `along` its width and `down` its height.
pub fn point(shell: &mut Harness, id: &str, (along, down): (f32, f32)) -> (f32, f32) {
    let (x, y, width, height) = shell.bounds(id);
    (x + width * along, y + height * down)
}

/// Brings the pointer over the tile `id`, beside its buttons.
pub fn over(shell: &mut Harness, id: &str) {
    let at = point(shell, id, (0.5, 0.95));
    shell.move_to(at);
}

/// The words in the middle of the tile `id` that are drawn, from the left. In
/// a window that moves they are those at rest.
pub fn words(shell: &mut Harness, id: &str) -> Vec<String> {
    let (x, y, width, height) = shell.bounds(id);
    let mut drawn: Vec<(f32, String)> = shell
        .quads()
        .iter()
        .filter(|quad| {
            let at = (quad.x + quad.width / 2.0, quad.y + quad.height / 2.0);
            quad.opacity > 0.0
                && (x..x + width).contains(&at.0)
                && (y + 44.0..y + height - 44.0).contains(&at.1)
        })
        .filter_map(|quad| match &quad.content {
            QuadContent::Text { text, .. } => Some((quad.x, text.clone())),
            _ => None,
        })
        .collect();
    drawn.sort_by(|a, b| a.0.total_cmp(&b.0));
    drawn.into_iter().map(|(_, text)| text).collect()
}

/// Lets pass what the second press of a double one may take.
pub fn later(shell: &mut Harness) {
    let then = Instant::now() + SECOND_PRESS + Duration::from_millis(50);
    shell.tree.tick_timers_at(then);
    shell.pass();
}

/// Presses the button `which` ("button" or "add") of the tile `id`, which the
/// pointer comes to, long after any press before.
pub fn press(shell: &mut Harness, id: &str, which: &str) {
    over(shell, id);
    later(shell);
    shell.click(&format!("{id}-{which}"));
    shell.pass();
}
