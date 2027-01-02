//! The stops of the keyboard on the pictures of the canvas ([`stops`]).
//!
//! Tab stops once, on the picture the keyboard was on last, and goes on into
//! the bar of that one. The arrows go to the nearest picture on their side,
//! Home and End to the first and the last, and Enter puts the picture on the
//! whole screen as a double click does.
//!
//! They lie apart from the cells and before them: a group that Tab enters once
//! lets it out at once, so a bar in it would never be reached. They show
//! nothing, the ring is drawn by the picture itself, and take no pointer.

use lurq::{
    app::{ctx::FocusHandle, events::KeyboardEvent},
    components::Stack,
    core::{ElementRef, Signal},
    node::FocusGroup,
};

use crate::{
    commands::Command,
    components::{
        control::{Said, arrow, stop_around},
        stream_tile::stream_words,
        stream_view::cell_id,
        surface::FILL,
    },
    model::{Cell, StreamName, UserId, VoiceRoom, nearest},
    view_model::{ShellModel, set_if_changed},
};

/// A picture with a stop on it.
pub(super) struct Stop {
    pub(super) stream: StreamName,
    pub(super) cell: Cell,
    pub(super) place: ElementRef,
}

/// A stop on each picture of `all`. Tab enters at `entry`, and `kept` is told
/// where the keyboard is.
pub(super) fn stops(
    (model, (room, me)): (&ShellModel, (&VoiceRoom, UserId)),
    all: &[Stop],
    (kept, entry): (&Signal<Option<StreamName>>, Option<StreamName>),
    focus: &FocusHandle,
) -> Stack {
    let cells: Vec<Cell> = all.iter().map(|stop| stop.cell).collect();
    let places: Vec<ElementRef> = all.iter().map(|stop| stop.place.clone()).collect();
    let mut group = Stack::new()
        .key("stream-canvas-stops")
        .id("stream-canvas-stops")
        .absolute(0.0, 0.0, FILL, FILL)
        .pointer_events_none()
        .focus_group(FocusGroup::both().one_stop(true).wrap(false));
    for (
        index,
        Stop {
            stream,
            cell,
            place,
        },
    ) in all.iter().enumerate()
    {
        let (cells, places, focus) = (cells.clone(), places.clone(), focus.clone());
        let goes = move |event: KeyboardEvent| {
            let Some(way) = arrow(&event).filter(|_| event.focus_within) else {
                return;
            };
            event.prevent_default();
            if let Some(next) = nearest(&cells, index, way) {
                focus.focus_visible(&places[next]);
            }
        };
        let (now, stream) = (kept.clone(), *stream);
        let owner = room.members.iter().find(|member| member.user == stream.0);
        let owner = owner.map_or("", |member| member.name.as_str());
        let fill = Command::SetFullscreen(Some(stream.into()));
        group = group.child(
            stop_around()
                .id(cell_id("stream-stop", stream))
                .absolute(cell.x, cell.y, cell.width, cell.height)
                .called(&stream_words(owner, stream.1, stream.0 == me))
                .focus_entry(entry == Some(stream))
                .on_focus(move || set_if_changed(&now, Some(stream)))
                .on_key_down(goes)
                .on_click(model.command_if_meant(fill))
                .ref_element(place.clone()),
        );
    }
    group
}
