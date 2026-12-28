//! A join code as a QR code.

use lurq::{
    components::{Column, Row, Spacer},
    layout::layout_kind::Justify,
};

use super::{EXPLANATION, title};
use crate::{
    commands::{AdminCommand, Command},
    components::{
        party_settings::{BUTTON, plain_button, primary_button},
        qr::qr_code,
        surface::{FILL, sentence},
    },
    model::JoinQr,
    msg,
    theme::{TextRole, Tokens, typography::paragraph},
    view_model::ShellModel,
};

/// The side of the QR code of a join link.
const QR: f32 = 232.0;
/// How high everything under the title is.
pub(super) const HEIGHT: f32 = 6.0 + EXPLANATION + 16.0 + QR + 12.0 + 32.0 + 20.0 + BUTTON;

/// A join code as a QR code: the picture holds the code in its other
/// spelling, the `parties://` link, and a phone that scans it joins with
/// the address, the party's key and the secret.
pub(super) fn content(tokens: &Tokens, model: &ShellModel, column: Column, qr: &JoinQr) -> Column {
    column
        .child(title(tokens, msg::prompt_qr_title()))
        .child(Spacer::new().height(6.0))
        .child(sentence(
            EXPLANATION,
            paragraph(
                TextRole::Detail,
                tokens.text_secondary,
                &msg::prompt_qr_point(&qr.party),
            )
            .id("prompt-body"),
        ))
        .child(Spacer::new().height(16.0))
        .child(
            Row::new()
                .width(FILL)
                .height(QR)
                .justify(Justify::Center)
                .child(qr_code(tokens, &qr.link, QR)),
        )
        .child(Spacer::new().height(12.0))
        .child(
            sentence(
                32.0,
                paragraph(
                    TextRole::Caption,
                    tokens.text_muted,
                    &msg::prompt_qr_warning(&qr.validity),
                )
                .id("qr-warning"),
            )
            .justify(Justify::Center),
        )
        .child(Spacer::new().height(20.0))
        .child(
            Row::new()
                .width(FILL)
                .height(BUTTON)
                .spacing(8.0)
                .justify(Justify::End)
                .child(
                    plain_button(tokens, "qr-copy-link", msg::prompt_qr_copy_link())
                        .on_click(model.admin(AdminCommand::CopyJoinLink)),
                )
                .child(
                    primary_button(tokens, "prompt-cancel", None, msg::common_done())
                        .autofocus(true)
                        .on_click(model.command(Command::CancelPrompt)),
                ),
        )
}
