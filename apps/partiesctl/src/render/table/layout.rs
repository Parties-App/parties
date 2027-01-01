//! Rows as columns.

use parties_proto::v2;

/// Lays rows out in columns: every column as wide as its widest cell, two
/// spaces between columns, the last column not padded. Width is counted in
/// characters.
#[must_use]
pub fn columns(headers: &[&str], rows: &[Vec<String>]) -> String {
    let count = rows
        .iter()
        .map(Vec::len)
        .chain([headers.len()])
        .max()
        .unwrap_or(0);
    let mut widths = vec![0usize; count];
    for (width, header) in widths.iter_mut().zip(headers) {
        *width = header.chars().count();
    }
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let mut text = String::new();
    let mut write_row = |cells: &mut dyn Iterator<Item = &str>| {
        let mut line = String::new();
        for (index, cell) in cells.enumerate() {
            if index > 0 {
                line.push_str("  ");
            }
            line.push_str(cell);
            if index + 1 < widths.len() {
                let pad = widths[index].saturating_sub(cell.chars().count());
                line.extend(core::iter::repeat_n(' ', pad));
            }
        }
        text.push_str(line.trim_end());
        text.push('\n');
    };
    if !headers.is_empty() {
        write_row(&mut headers.iter().copied());
    }
    for row in rows {
        write_row(&mut row.iter().map(String::as_str));
    }
    text
}

/// A list of fields: `name  value`, the names padded to one width.
pub(super) fn fields(rows: &[(&str, String)]) -> String {
    let rows: Vec<Vec<String>> = rows
        .iter()
        .map(|(name, value)| vec![(*name).to_owned(), value.clone()])
        .collect();
    columns(&[], &rows)
}

/// A channel as `shown`; one that was changed and that the member may not see
/// is `None`.
pub(super) fn if_seen(
    channel: Option<&v2::Channel>,
    shown: impl FnOnce(&v2::Channel) -> String,
) -> String {
    let unseen = || "done, but you may not see the channel\n".to_owned();
    channel.map_or_else(unseen, shown)
}
