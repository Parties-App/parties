//! The streams a client watches: where its state has them, and the names of
//! what lies on their pictures.

use serde_json::Value;

use crate::client::{Area, Client, Res, State};
use crate::press::{self, Pressed};
use crate::tree::{Layout, Node};

/// The first stream the client watches; null without any.
#[must_use]
pub fn first(state: &State) -> &Value {
    &state.at("watching.streams")[0]
}

/// Whether the client watches a stream.
#[must_use]
pub fn is_watching(state: &State) -> bool {
    first(state).is_object()
}

/// The name of what lies on the picture of the screen `owner` shares, in the
/// window. On the whole screen it is `what` alone.
#[must_use]
pub fn on_screen_of(owner: u64, what: &str) -> String {
    format!("{what}-{owner}-screen")
}

/// Presses `what` there and records what the window does.
///
/// # Errors
///
/// When there is no such element or the client cannot be driven.
pub fn press_on_screen_of(client: &Client, owner: u64, what: &str) -> Res<Pressed> {
    press::press(client, &on_screen_of(owner, what), what, &Area::Window)
}

/// The picture of a watched stream: the one on the whole screen, or else the
/// first of the canvas.
#[must_use]
pub fn picture(layout: &Layout) -> Option<&Node> {
    let is_cell = |node: &&Node| {
        let whose = node
            .id
            .as_deref()
            .and_then(|id| id.strip_prefix("stream-view-"));
        !node.dropped && whose.is_some_and(|whose| whose.starts_with(|c: char| c.is_ascii_digit()))
    };
    let whole = layout.by_id("stream-view");
    whole.or_else(|| layout.nodes.iter().find(is_cell))
}
