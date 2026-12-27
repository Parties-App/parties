//! The button on the tile of a share of the user that opens the diagnostics
//! card of it.

use lurq::{
    components::Row,
    layout::layout_kind::Justify,
    node::{Element, HitTestBehavior},
};

use crate::{
    commands::Command,
    components::{
        control::Named,
        icon::Icon,
        icon_button,
        surface::{FILL, surfaced},
    },
    model::{RoomStream, StreamSource},
    msg,
    theme::{Surface, Tokens, tokens::RADIUS_CHIP},
    view_model::ShellModel,
};

/// The button on the tile of a share of the user that opens its
/// diagnostics card over the room, lit while that card is open. `None`
/// for the stream of somebody else: their card is on the canvas.
/// `id` is the id of the tile.
pub(crate) fn share_button(
    tokens: &Tokens,
    model: &ShellModel,
    id: &str,
    stream: &RoomStream,
) -> Option<Element> {
    if model.me().user != stream.owner || stream.source == StreamSource::Music {
        return None;
    }
    let open = model
        .diagnostics()
        .share
        .is_some_and(|share| share.source == stream.source);
    let (surface, color) = if open {
        (tokens.control_lit, tokens.accent)
    } else {
        (tokens.overlay_chip, tokens.text)
    };
    let button = surfaced!(
        icon_button(
            tokens,
            Icon::Speaking,
            14.0,
            color,
            (28.0, 28.0),
            RADIUS_CHIP,
            tokens.control_hover.fill,
        )
        .id(format!("{id}-diagnostics"))
        .on_click(model.command_if_meant(Command::SetShareDiagnostics(
            (!open).then_some(stream.source)
        ))),
        Surface {
            radius: RADIUS_CHIP,
            ..surface
        }
    );
    let button = if open { button.class("on") } else { button };
    Some(button.named(msg::control_diagnostics()))
}

/// [`share_button`] where the tile of a stream has its buttons: at the top
/// right of its picture, left of the one that opens the stream. A press
/// beside it reaches what is under the row it stands in.
pub(crate) fn share_button_on_picture(
    tokens: &Tokens,
    model: &ShellModel,
    id: &str,
    stream: &RoomStream,
) -> Option<Row> {
    let button = share_button(tokens, model, id, stream)?;
    Some(
        Row::new()
            .absolute(0.0, 12.0, FILL, 28.0)
            // The button that opens the stream, and the room between.
            .padding_right(12.0 + 28.0 + 8.0)
            .justify(Justify::End)
            .hit_test(HitTestBehavior::ContentOnly)
            .child(button),
    )
}
