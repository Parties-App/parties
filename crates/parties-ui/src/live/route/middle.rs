//! What the middle of the window shows, where the user asks for it by name.

use super::{Sources, ViewState, front};
use crate::model::CenterView;

/// The room the user is in, if it is one of the party in front.
pub(super) fn show_room(view: &mut ViewState, sources: &Sources) {
    if front(view, sources).is_none_or(|(_, session)| session.data.own_room().is_none()) {
        return;
    }
    // Already on the room: back from the canvas to its tiles.
    if view.center == CenterView::Room {
        view.watched.clear_canvas();
    }
    view.center = CenterView::Room;
}
