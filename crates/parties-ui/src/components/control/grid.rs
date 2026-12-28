//! A list whose rows hold several controls each: one stop of Tab, with the
//! arrows going both ways.

use std::sync::Arc;

use lurq::{
    components::{Button, Column, Row},
    node::{FocusGroup, FocusRows},
};

/// The rows of a [`grid`]. All of them are built.
struct GridRows(usize);

impl FocusRows for GridRows {
    fn count(&self) -> usize {
        self.0
    }

    fn label(&self, _row: usize) -> Option<String> {
        None
    }

    fn reveal(&self, _row: usize) {}
}

/// Makes `column` a list of `rows` rows that hold several controls each,
/// one stop of Tab: up and down go from row to row and keep to the place
/// in the row, left and right go along a [`grid_row`]. Each control says
/// where it is ([`InGrid::cell`]).
pub(crate) fn grid(column: Column, rows: usize) -> Column {
    column
        .focus_group(
            FocusGroup::vertical()
                .one_stop(true)
                .pages(true)
                .wrap(false),
        )
        .focus_rows(Arc::new(GridRows(rows)))
}

/// Makes `row` a row of a [`grid`], along which left and right go.
pub(crate) fn grid_row(row: Row) -> Row {
    row.focus_group(FocusGroup::horizontal().wrap(false))
}

/// A control in a [`grid`].
pub(crate) trait InGrid: Sized {
    /// Its row, and its place in the row.
    fn cell(self, row: usize, column: usize) -> Self;
}

macro_rules! in_grid {
    ($($builder:ty),* $(,)?) => {$(
        impl InGrid for $builder {
            fn cell(self, row: usize, column: usize) -> Self {
                self.focus_row(row).focus_column(column)
            }
        }
    )*};
}

in_grid!(Button, Column);
