//! The sheet that asks where the user's picture comes from: the camera of the
//! phone, or its photos. Where the camera may not be used it says why instead.

use lurq::components::Column;

use super::{
    buttons::wide_button,
    frame::{Frame, GAP},
    sheet_parts::{chosen, group_row, grouped, sheet},
};
use crate::{
    commands::Command,
    components::{
        icon::{Icon, icon},
        surface::FILL,
    },
    model::OwnPictureMenu,
    msg,
    theme::{TextRole, Tokens, typography::paragraph},
    view_model::ShellModel,
};

const SIGN: f32 = 28.0;

/// What a button that changes the picture does: it opens the sheet where a
/// photo can be taken, and elsewhere what it did `at_once`.
pub(super) fn changes(model: &ShellModel, at_once: Command) -> Command {
    if model.takes_photos() {
        Command::OpenOwnPictureMenu
    } else {
        at_once
    }
}

pub(super) fn own_picture_sheet(
    tokens: &Tokens,
    frame: &Frame,
    model: &ShellModel,
    menu: OwnPictureMenu,
) -> Column {
    let choose = match menu {
        OwnPictureMenu::New => Command::ChangePicture,
        OwnPictureMenu::Another => Command::ChooseAnotherPicture,
        OwnPictureMenu::CameraRefused => return camera_refused(tokens, frame, model),
    };
    let row = |glyph, label| {
        group_row(
            tokens,
            Some((glyph, tokens.text_secondary)),
            tokens.text,
            label,
        )
    };
    let rows = [
        row(Icon::Photo, msg::phone_take_photo())
            .id("phone-picture-take")
            .on_click(chosen(model, Command::TakePicture)),
        row(Icon::Image, msg::phone_choose_photo())
            .id("phone-picture-choose")
            .on_click(chosen(model, choose)),
    ];
    sheet(frame)
        .id("phone-picture-sheet")
        .child(
            paragraph(
                TextRole::HeadingLarge,
                tokens.text,
                msg::phone_your_picture(),
            )
            .id("phone-picture-title")
            .width(FILL),
        )
        .child(grouped(tokens, rows))
}

/// The user does not let Parties use the camera, and the system does not ask
/// them again: only its settings help.
fn camera_refused(tokens: &Tokens, frame: &Frame, model: &ShellModel) -> Column {
    let words = Column::new()
        .width(FILL)
        .spacing(4.0)
        .child(
            paragraph(
                TextRole::HeadingLarge,
                tokens.text,
                msg::phone_camera_refused(),
            )
            .id("phone-picture-why")
            .width(FILL),
        )
        .child(
            paragraph(
                TextRole::Body,
                tokens.text_secondary,
                msg::phone_camera_refused_hint(),
            )
            .id("phone-picture-why-hint")
            .width(FILL),
        );
    let (accent, plain) = (
        (tokens.send, tokens.on_accent),
        (tokens.control, tokens.text),
    );
    let settings = wide_button(tokens, accent, None, msg::phone_open_settings())
        .id("phone-picture-settings")
        .on_click(model.command(Command::OpenPhoneSettings));
    let cancel = wide_button(tokens, plain, None, msg::common_cancel())
        .id("phone-picture-cancel")
        .on_click(model.command(Command::CloseMenus));
    sheet(frame)
        .id("phone-picture-refused")
        .child(icon(Icon::CameraOff, SIGN, tokens.idle))
        .child(words)
        .child(
            Column::new()
                .width(FILL)
                .spacing(GAP)
                .child(settings)
                .child(cancel),
        )
}
