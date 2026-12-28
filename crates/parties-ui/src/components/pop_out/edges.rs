//! The edges of the window of a popped-out stream, which change its size.

use lurq::{
    app::{
        events::{MouseButton, MouseEvent},
        window::{WindowHandle, WindowResizeDirection},
    },
    components::Row,
    node::{CursorIcon, Element, color::Color},
};

use crate::model::Edge;

/// How wide the zone along each edge is that changes the size of the
/// window, in logical pixels; a corner is a square of twice that.
const EDGE: f32 = 6.0;

/// What a drag of each edge of the window is to the toolkit.
const fn direction(edge: Edge) -> WindowResizeDirection {
    match edge {
        Edge::Left => WindowResizeDirection::West,
        Edge::Right => WindowResizeDirection::East,
        Edge::Top => WindowResizeDirection::North,
        Edge::Bottom => WindowResizeDirection::South,
        Edge::TopLeft => WindowResizeDirection::NorthWest,
        Edge::TopRight => WindowResizeDirection::NorthEast,
        Edge::BottomLeft => WindowResizeDirection::SouthWest,
        Edge::BottomRight => WindowResizeDirection::SouthEast,
    }
}

const fn cursor(edge: Edge) -> CursorIcon {
    match edge {
        Edge::Left => CursorIcon::WResize,
        Edge::Right => CursorIcon::EResize,
        Edge::Top => CursorIcon::NResize,
        Edge::Bottom => CursorIcon::SResize,
        Edge::TopLeft => CursorIcon::NwResize,
        Edge::TopRight => CursorIcon::NeResize,
        Edge::BottomLeft => CursorIcon::SwResize,
        Edge::BottomRight => CursorIcon::SeResize,
    }
}

/// The zones along the edges and in the corners of a window of `width` by
/// `height` that change its size: a press starts the system's own resize,
/// which the platform keeps in proportion.
pub(super) fn resize_zones(window: &WindowHandle, width: f32, height: f32) -> Vec<Element> {
    let corner = EDGE * 2.0;
    let along = |length: f32| (length - corner * 2.0).max(0.0);
    Edge::ALL
        .into_iter()
        .map(|edge| {
            let (x, y, wide, high) = match edge {
                Edge::Left => (0.0, corner, EDGE, along(height)),
                Edge::Right => (width - EDGE, corner, EDGE, along(height)),
                Edge::Top => (corner, 0.0, along(width), EDGE),
                Edge::Bottom => (corner, height - EDGE, along(width), EDGE),
                Edge::TopLeft => (0.0, 0.0, corner, corner),
                Edge::TopRight => (width - corner, 0.0, corner, corner),
                Edge::BottomLeft => (0.0, height - corner, corner, corner),
                Edge::BottomRight => (width - corner, height - corner, corner, corner),
            };
            let window = window.clone();
            Row::new()
                .id(format!("pop-out-edge-{edge:?}").to_lowercase())
                .absolute(x.max(0.0), y.max(0.0), wide, high)
                .background(Color::new(0, 0, 0, 0))
                .cursor(cursor(edge))
                .on_mouse_down(move |event: MouseEvent| {
                    if event.button == MouseButton::Left {
                        window.start_resize(direction(edge));
                        event.prevent_default();
                        event.stop_immediate_propagation();
                    }
                })
                .into()
        })
        .collect()
}
