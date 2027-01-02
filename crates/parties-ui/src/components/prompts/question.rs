//! A question: before something that cannot be taken back, and before the page of
//! a plugin is opened for the first time.

use lurq::{
    components::{Column, Spacer},
    node::Element,
};

use super::{PADDING, WIDTH, accept_button, buttons, danger_button, title};
use crate::{
    commands::Command,
    components::surface::{FILL, sentence},
    model::{Confirm, ConfirmAction},
    theme::{TextRole, Tokens, typography::paragraph},
    view_model::ShellModel,
};

/// Above the text.
const ABOVE: f32 = 10.0;
/// The text of a question before something that cannot be taken back: two lines.
const TEXT: f32 = 40.0;
/// What is added under the text about a plugin, and the space above it.
const ADDED: f32 = 8.0 + TextRole::Detail.line();
/// The lines that text has: with the longest names of an activity and its maker
/// it takes the most.
const LINES: (usize, usize) = (3, 7);
/// How wide a letter of it is at the most, on the average of a text.
const LETTER: f32 = 7.0;

fn asks_about_a_plugin(confirm: &Confirm) -> bool {
    matches!(confirm.action, ConfirmAction::OpenActivity(_))
}

/// The text, and what is added under it.
fn parts(confirm: &Confirm) -> (&str, &str) {
    confirm
        .body
        .split_once('\n')
        .unwrap_or((confirm.body.as_str(), ""))
}

fn about_height(text: &str) -> f32 {
    let in_a_line = ((WIDTH - 2.0 * PADDING) / LETTER) as usize;
    let lines = text.chars().count().div_ceil(in_a_line);
    lines.clamp(LINES.0, LINES.1) as f32 * TextRole::Detail.line()
}

/// The height of the text with the space above it.
pub(super) fn height(confirm: &Confirm) -> f32 {
    let text = if asks_about_a_plugin(confirm) {
        about_height(parts(confirm).0) + ADDED
    } else {
        TEXT
    };
    ABOVE + text
}

/// The way out first. The way through is in red where it cannot be taken back.
pub(super) fn content(
    tokens: &Tokens,
    model: &ShellModel,
    column: Column,
    confirm: &Confirm,
) -> Column {
    let column = column
        .child(title(tokens, &confirm.title))
        .child(Spacer::new().height(ABOVE));
    let said = |text: &str| {
        paragraph(TextRole::Detail, tokens.text_secondary, text)
            .id("prompt-body")
            .width(FILL)
    };
    let (column, accept): (Column, Element) = if asks_about_a_plugin(confirm) {
        let (about, added) = parts(confirm);
        let added = paragraph(TextRole::Detail, tokens.text_muted, added).id("prompt-added");
        let column = column
            .child(sentence(about_height(about), said(about)))
            .child(Spacer::new().height(8.0))
            .child(sentence(TextRole::Detail.line(), added));
        (column, accept_button(tokens, model, &confirm.accept).into())
    } else {
        let accept = danger_button(tokens, "prompt-accept", &confirm.accept)
            .on_click(model.command(Command::AcceptPrompt));
        let column = column.child(said(&confirm.body).min_height(TEXT));
        (column, accept.into())
    };
    column
        .child(Spacer::new().height(20.0))
        .child(buttons(tokens, model, accept))
}
