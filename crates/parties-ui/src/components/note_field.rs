//! The field a report has for a few words, in the dialog of the desktop and in
//! the sheet of the phone.

use lurq::{app::events::TextInputEvent, components::TextInput, core::Signal};

use super::control::Said;
use crate::{
    model::fitting_note,
    msg,
    theme::{TextRole, Tokens, typography::text_area},
};

/// The field over `words`, `height` high with the space around its text, in
/// which so many whole `lines` fit.
///
/// Its place must take its height from it. In one of a given height lurq
/// counts no more of the lines that wrapped than fit, and does not follow the
/// caret below them.
pub(super) fn note_field(
    tokens: &Tokens,
    words: Signal<String>,
    height: f32,
    lines: u16,
) -> TextInput {
    text_area(TextRole::Body, tokens.text, tokens.text_muted, words)
        .called(msg::report_note())
        .placeholder(msg::report_note_hint())
        .caret_color(tokens.accent)
        .selection_color(tokens.accent_line)
        .on_input(holds_a_note)
        .flex(1.0)
        .rows(1, usize::from(lines))
        .min_height(height)
}

/// A note takes no more than a report holds. What is typed into a full one
/// is not taken; of a longer text that is put in, as much as there is room
/// for.
fn holds_a_note(event: TextInputEvent) {
    let Some(fitting) = fitting_note(&event.new_value) else {
        return;
    };
    event.prevent_default();
    let before = event.value.get_untracked();
    // Only an addition at the end: anything else would push out words that
    // are there.
    if fitting.len() > before.len() && fitting.starts_with(&before) {
        event.value.set(fitting);
    }
}
