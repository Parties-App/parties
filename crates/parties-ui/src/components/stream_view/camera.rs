//! The camera of the member whose screen is watched, in a corner of that
//! screen ([`camera_layer`]).

use lurq::{
    app::events::DragEvent,
    components::{Rect, Row, Stack, Video},
    layout::{Alignment, layout_kind::Justify},
    node::{CursorIcon, Element, HitTestBehavior},
};

use super::{Place, on_picture::LARGE_SIZES};
use crate::{
    commands::Command,
    components::{
        control::{Named, dragged},
        icon::{Icon, icon},
        surface::{FILL, throwing},
    },
    model::{CameraInset, InsetFrame, InsetMargins, StreamName, StreamSource},
    msg,
    theme::{Tokens, tokens::RADIUS_BLOCK},
    view_model::ShellModel,
};

/// The room the small picture of a camera keeps to what lies along the top
/// and the bottom of the stream while it rests in a corner.
const CAMERA_CLEARANCE: f32 = 8.0;
/// Where that picture rests: beside the edges of the stream, under who
/// shares it and over the bar of controls. No small cell has one.
const CAMERA_MARGINS: InsetMargins = InsetMargins {
    left: LARGE_SIZES.inset,
    top: LARGE_SIZES.inset + LARGE_SIZES.chip + CAMERA_CLEARANCE,
    right: LARGE_SIZES.inset,
    bottom: LARGE_SIZES.inset + LARGE_SIZES.bar + CAMERA_CLEARANCE,
};

/// The camera of the member whose screen `stream` is: a small picture in a
/// corner of the stream, with rounded corners and the edge of a panel.
///
/// It lies in a layer of its own over the stream, which takes no press
/// itself. A drag moves the picture with the pointer and never out of the
/// stream's area; let go, it goes to the nearest corner
/// ([`Command::MoveStreamCamera`]); the arrows move it from corner to
/// corner. The arithmetic is the model's
/// ([`InsetFrame`]); where the picture is during a drag is the toolkit's
/// ([`ShellModel::camera_drag_signal`]).
///
/// `area` is the size of the stream's place, `pointer` the pointer over
/// the small picture, and `stops` whether Tab stops at it.
pub(super) fn camera_layer(
    tokens: &Tokens,
    model: &ShellModel,
    stream: StreamName,
    (inset, place): (CameraInset, Place<'_>),
    (area, pointer, stops): ((f32, f32), CursorIcon, bool),
) -> Stack {
    let live = model.stream_surface(stream.0, StreamSource::Camera);
    let size = InsetFrame::size_in(
        area,
        live.as_ref().map(|image| (image.width(), image.height())),
    );
    let frame = InsetFrame {
        area,
        size,
        margins: CAMERA_MARGINS,
    };
    let drag = model.camera_drag_signal(stream);
    let rest = frame.rest(inset.corner);
    let held = drag.get();
    let (x, y) = held.unwrap_or(rest);

    let picture: Element = match live {
        Some(live) => Video::new(live)
            .cover()
            .id(place.id("stream-camera-live"))
            .width(FILL)
            .height(FILL)
            .into(),
        // Asked for, and no picture yet.
        None => Row::new()
            .width(FILL)
            .height(FILL)
            .align_items(Alignment::Center)
            .justify(Justify::Center)
            .child(icon(Icon::Camera, 20.0, tokens.text_muted))
            .into(),
    };
    let (let_go, by_key) = (model.clone(), model.clone());
    let (moving, ending) = (drag.clone(), drag);
    let small = dragged(tokens, Stack::new(), move |right, down| {
        let to = inset.corner.beside((right, down));
        if to != inset.corner {
            by_key.dispatch(Command::MoveStreamCamera(stream, to));
        }
    })
    .id(place.id("stream-camera"))
    .class(inset.corner.slug())
    .tab_stop(stops)
    .size(size.0, size.1)
    .rounded(RADIUS_BLOCK)
    .clip()
    .background(tokens.well.fill)
    .cursor(pointer)
    .on_drag_move(move |event: DragEvent| {
        // The render that made this handler may be a move behind: the
        // signal says where the picture is now.
        let from = moving.get_untracked().unwrap_or(rest);
        moving.set(Some(frame.moved(from, (event.delta_x, event.delta_y))));
    })
    .on_drag_end(move |_: DragEvent| {
        if let Some(at) = ending.get_untracked() {
            ending.set(None);
            let_go.dispatch(Command::MoveStreamCamera(stream, frame.nearest(at)));
        }
    })
    .child(picture)
    // The edge of a panel, over the picture.
    .child(
        Rect::new(FILL, FILL)
            .absolute(0.0, 0.0, FILL, FILL)
            .rounded(RADIUS_BLOCK)
            .border_inside(1.0, tokens.overlay_panel.border)
            .pointer_events_none(),
    );
    let small = if held.is_some() {
        small.class("dragged")
    } else {
        small
    };
    Stack::new()
        .id(place.id("stream-camera-layer"))
        .absolute(0.0, 0.0, FILL, FILL)
        // Only the small picture takes the pointer: everything else of
        // the stream stays within reach under the layer.
        .hit_test(HitTestBehavior::ContentOnly)
        .child(
            // What places the picture and what throws its shadow is
            // around it: the tooltip hangs from the picture itself.
            throwing(
                Stack::new()
                    .absolute(x, y, size.0, size.1)
                    .rounded(RADIUS_BLOCK),
                tokens.menu.shadow,
            )
            .child(
                // By its key it is the same one when the bar, which has
                // such controls too, comes and goes.
                small
                    .named_if(msg::control_stream_camera(), pointer != CursorIcon::None)
                    .key("stream-camera"),
            ),
        )
}
