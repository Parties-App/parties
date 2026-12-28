//! A row of "Your keys": what the key is, when it was added, which parties lack
//! it, and the buttons that link it to them and that remove it.

use lurq::{
    components::{Column, Row},
    layout::{Alignment, layout_kind::Justify},
    node::Element,
};

use super::{BUTTON, button};
use crate::components::control::Waits;
use crate::components::icon::{Icon, icon};
use crate::components::key_button::{KeyButton, KeyButtonProps, Place};
use crate::components::surface::{FILL, surfaced};
use crate::components::unavailable::UNAVAILABLE;
use crate::{
    commands::Command,
    model::{KeyEntry, KeyKind, MissingKey, TouchPhase},
    msg,
    theme::{
        Surface, TextRole, Tokens,
        tokens::RADIUS_CHIP,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// The least height of a row, and of one that says which parties lack the key.
const KEY_ROW: f32 = 60.0;
const KEY_ROW_MISSING: f32 = 75.0;

/// How high the row of `key` is, where nothing in it wraps.
pub(super) fn key_row_height(key: &KeyEntry) -> f32 {
    if key.missing.is_some() {
        KEY_ROW_MISSING
    } else {
        KEY_ROW
    }
}

/// "Link key", which ends the request while the key is being asked.
fn link(model: &ShellModel, key: u32, missing: &MissingKey) -> Element {
    let touch = missing.touch;
    let (word, command) = match touch.phase {
        TouchPhase::Ready => (touch.link_label(), Some(Command::LinkKey(key))),
        TouchPhase::Waits => (touch.link_label(), None),
        TouchPhase::Asked(_) => (msg::common_cancel(), Some(Command::KeyDialogCancel)),
        TouchPhase::Answered(_) => (msg::common_cancel(), None),
    };
    let props = KeyButtonProps {
        model: model.clone(),
        id: format!("key-{key}-link"),
        place: Place::Row(BUTTON),
        recommended: false,
        word,
        command,
        at_once: false,
    };
    Element::component_keyed::<KeyButton>("link", props)
}

/// The row of `key`. "Remove" waits while the key is being removed, and while
/// it is being linked.
pub(super) fn key_row(tokens: &Tokens, model: &ShellModel, key: &KeyEntry, removing: bool) -> Row {
    let glyph = match key.kind {
        KeyKind::Passkey => Icon::Fingerprint,
        KeyKind::HardwareKey => Icon::Key,
    };
    let missing = key.missing.as_ref();
    let linking = missing.is_some_and(|missing| missing.touch.is_under_way());
    let remove = button(tokens, msg::common_remove()).id(format!("key-{}-remove", key.id));
    let remove = if removing || linking {
        remove.opacity(UNAVAILABLE).waits()
    } else {
        remove.on_click(model.command(Command::RemoveKey(key.id)))
    };
    let mut about = Column::new()
        .flex(1.0)
        .spacing(3.0)
        .child(text(TextRole::Label, tokens.text, &key.name))
        .child(paragraph(TextRole::Caption, tokens.text_muted, &key.detail).width(FILL));
    if let Some(missing) = missing {
        about = about.child(
            paragraph(TextRole::Caption, tokens.text_secondary, &missing.line())
                .id(format!("key-{}-missing", key.id))
                .width(FILL),
        );
    }
    let mut row = Row::new()
        .id(format!("key-{}", key.id))
        .width(FILL)
        .min_height(key_row_height(key))
        .padding_horizontal(12.0)
        .padding_vertical(10.0)
        .spacing(12.0)
        .align_items(Alignment::Center)
        .child(
            surfaced!(
                Row::new()
                    .size(32.0, 32.0)
                    .align_items(Alignment::Center)
                    .justify(Justify::Center),
                Surface {
                    radius: RADIUS_CHIP,
                    ..tokens.card
                }
            )
            .child(icon(glyph, 16.0, tokens.text_secondary)),
        )
        .child(about);
    if let Some(missing) = missing.filter(|missing| missing.has_button()) {
        row = row.child(link(model, key.id, missing));
    }
    row.child(remove)
}
