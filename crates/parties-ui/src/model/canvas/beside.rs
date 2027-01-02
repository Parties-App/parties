//! How the page of an activity and the pictures of the streams share the canvas.
//!
//! A page has no proportions and is not cut, so the rule for the pictures
//! ([`arrange`](super::arrange)) does not place it: it has a column at the right,
//! and the pictures have what is left. Where that is too little for them, only what
//! the user opened last is drawn. The other is open still and comes back with the
//! room for it.
//!
//! The rule is in `docs/design/specs/plugins.md`, "The page on the canvas, beside
//! other things".

use super::super::watching::StreamName;
use super::CANVAS_GAP;

/// How wide the column of a page is, and how wide where the pictures would have
/// less than [`PICTURES_LEAST`] beside that.
const COLUMNS: [f32; 2] = [400.0, 340.0];
const PICTURES_LEAST: f32 = 480.0;

/// How wide the column of a page is beside pictures, on a canvas of this width.
/// `None` where there is room for only one of the two.
pub fn page_column(width: f32) -> Option<f32> {
    let mut columns = COLUMNS.into_iter();
    columns.find(|column| width - CANVAS_GAP - column >= PICTURES_LEAST)
}

/// What is drawn on the canvas, of what is open there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OnCanvas {
    pub page: bool,
    pub pictures: bool,
}

impl OnCanvas {
    /// `page`: whether the page was opened after the pictures, if one is open on the
    /// canvas.
    pub const fn of(page: Option<bool>, pictures: bool, holds_both: bool) -> Self {
        match page {
            Some(is_last) if pictures => Self {
                page: holds_both || is_last,
                pictures: holds_both || !is_last,
            },
            _ => Self {
                page: page.is_some(),
                pictures,
            },
        }
    }
}

/// What the window drew of its canvas, for whoever owns the state: nothing is
/// received that is not drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanvasDrawn {
    /// The streams whose cells have room for the camera in their corner.
    pub camera_cells: Vec<StreamName>,
    /// A page and pictures have room beside each other.
    pub holds_both: bool,
}

impl Default for CanvasDrawn {
    /// Before the first canvas: nothing is held back for a size nobody knows.
    fn default() -> Self {
        Self {
            camera_cells: Vec::new(),
            holds_both: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::metrics::main_panel;

    /// What the stage of a room has inside its padding.
    fn canvas_of(window: (f32, f32), members: bool) -> f32 {
        main_panel(window, members).0 - 32.0
    }

    #[test]
    fn the_windows_of_the_design_have_their_columns() {
        for (window, members, width, column) in [
            ((1440.0, 900.0), true, 832.0, Some(340.0)),
            ((1440.0, 900.0), false, 1108.0, Some(400.0)),
            ((1020.0, 640.0), true, 412.0, None),
            ((1020.0, 640.0), false, 688.0, None),
            ((2560.0, 1440.0), true, 1952.0, Some(400.0)),
            ((2560.0, 1440.0), false, 2228.0, Some(400.0)),
        ] {
            let canvas = canvas_of(window, members);
            assert!((canvas - width).abs() <= 1.0, "{window:?} has {canvas}");
            assert_eq!(page_column(canvas), column, "{window:?} {members}");
        }
    }

    /// Over every width and back: each edge is passed once, at the same place both
    /// ways, and the pictures never have less than they need.
    #[test]
    fn nothing_jumps_to_and_fro_while_a_window_is_resized() {
        let widths: Vec<f32> = (0..=12_000).map(|at| 300.0 + at as f32 * 0.25).collect();
        let columns: Vec<_> = widths.iter().map(|width| page_column(*width)).collect();
        let edges: Vec<_> = (1..widths.len())
            .filter(|at| columns[*at] != columns[at - 1])
            .map(|at| (widths[at], columns[at]))
            .collect();
        assert_eq!(edges, [(828.0, Some(340.0)), (888.0, Some(400.0))]);
        for (width, column) in widths.iter().zip(&columns) {
            let left = column.map(|column| width - column - 8.0);
            assert!(left.is_none_or(|left| left >= 480.0), "{width}: {left:?}");
        }
        for (width, column) in widths.iter().zip(&columns).rev() {
            assert_eq!(page_column(*width), *column, "on the way back");
        }
    }

    #[test]
    fn what_was_opened_last_is_drawn_where_there_is_room_for_one() {
        let drawn = |page, pictures| OnCanvas { page, pictures };
        for holds_both in [true, false] {
            let of = |page, pictures| OnCanvas::of(page, pictures, holds_both);
            assert_eq!(of(None, false), drawn(false, false));
            assert_eq!(of(None, true), drawn(false, true));
            assert_eq!(of(Some(true), false), drawn(true, false));
            assert_eq!(of(Some(false), false), drawn(true, false), "alone");
            assert_eq!(of(Some(true), true), drawn(true, holds_both));
            assert_eq!(of(Some(false), true), drawn(holds_both, true));
        }
    }
}
