//! Names out of a stranger's file, in the text of an error.

/// The most characters of such a name an error repeats.
const MOST: usize = 80;

/// `name` with control characters written out and its end cut off: it is
/// printed on terminals and written to logs.
pub(crate) fn shown(name: &str) -> String {
    let mut shown: String = name
        .chars()
        .take(MOST)
        .flat_map(char::escape_debug)
        .collect();
    if name.chars().nth(MOST).is_some() {
        shown.push_str("...");
    }
    shown
}
