//! The Storage page of Settings: what Parties keeps on this computer.
//!
//! One card so far, "Pictures and plugins": the profile pictures of others,
//! the images of chats and the parts of plugins, kept so that they are not
//! fetched again. It says how much room they may take (a list, like every
//! setting that is one of a few values), how much they take now, and it has the
//! one control that removes them all. The last line says what keeping them means for
//! somebody who can read the disk: the files are sealed with a key their
//! party gives at sign-in, which is never written down
//! (`docs/architecture/08-client-design.md` section 6.4).

use lurq::{
    app::{ctx::FocusHandle, events::MouseEvent},
    components::{Button, Stack},
    node::{Element, dimension::Dimension},
};

use super::{
    control::{Off, Role, Said},
    icon::Icon,
    list_popup::opens_list,
    settings_app::{TALL_ROW, described_settings_card, setting},
    settings_voice::{device_field, icon_text_button, note},
    unavailable::UNAVAILABLE,
};
use crate::{
    commands::Command,
    model::{ListField, StorageSettings},
    msg,
    theme::{TextRole, Tokens},
    view_model::ShellModel,
};

/// Least width of the list of limits: a limit is a few characters.
const LIMIT_WIDTH: f32 = 148.0;
/// Height of the line under the settings of the card.
const FOOTNOTE: f32 = 16.0;

/// The cards of the page.
pub(crate) fn storage_cards(
    tokens: &Tokens,
    model: &ShellModel,
    focus: FocusHandle,
) -> Vec<Element> {
    vec![kept_files(tokens, model, &model.storage(), focus).into()]
}

/// "Pictures and plugins": the limit, what is kept now, and "Clear".
fn kept_files(
    tokens: &Tokens,
    model: &ShellModel,
    storage: &StorageSettings,
    focus: FocusHandle,
) -> Stack {
    // A client that keeps nothing has nothing to choose and nothing to
    // clear: both controls are dimmed and deaf, as everywhere.
    let unavailable = |control: Button| control.opacity(UNAVAILABLE).off();

    let called = msg::common_list_next(msg::storage_pictures(), msg::storage_keep());
    let limit = device_field(tokens, "storage-limit", Icon::Storage, &storage.limit)
        .width(Dimension::Auto)
        .min_width(LIMIT_WIDTH)
        .height(TALL_ROW)
        .called(&msg::common_list_next(&called, &storage.limit));
    let limit = if storage.keeps_files {
        opens_list(model, ListField::StorageLimit, limit)
    } else {
        unavailable(limit)
    };

    let clear = icon_text_button(tokens, Icon::Trash, msg::storage_clear())
        .id("storage-clear")
        .called(msg::storage_clear_name());
    let clear = if storage.can_clear {
        let (clears, list) = (
            model.command(Command::ClearStorage),
            model.list_anchor(ListField::StorageLimit),
        );
        clear.on_click(move |event: MouseEvent| {
            let by_key = event.from_keyboard;
            clears(event);
            // The button is no stop of the keyboard once nothing is kept.
            if by_key {
                focus.focus_visible(&list);
            }
        })
    } else {
        unavailable(clear)
    };
    let in_use = setting(
        tokens,
        (msg::storage_in_use(), &storage.kept),
        TextRole::Caption,
        clear,
        TALL_ROW,
    )
    .id("storage-kept");
    // Of all it can say only this is announced: what "Clear" came to.
    let in_use = if storage.is_empty() {
        in_use.role(Role::Status)
    } else {
        in_use
    };

    let footnote = note(tokens.text_muted, msg::storage_encrypted()).id("storage-note");

    described_settings_card(
        tokens,
        "settings-kept-files",
        (msg::storage_pictures(), Some(msg::storage_pictures_hint())),
        vec![
            (
                setting(
                    tokens,
                    (msg::storage_keep(), msg::storage_keep_hint()),
                    TextRole::Caption,
                    limit,
                    TALL_ROW,
                )
                .into(),
                TALL_ROW,
            ),
            (in_use.into(), TALL_ROW),
            (footnote.into(), FOOTNOTE),
        ],
    )
}
