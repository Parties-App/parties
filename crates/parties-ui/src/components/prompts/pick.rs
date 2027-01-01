//! The dialog that picks people or roles.

use lurq::{
    components::{Button, Column, Rect, Row, ScrollVertical, Spacer},
    layout::{Alignment, layout_kind::Justify},
    node::Element,
};

use super::super::{
    avatar::{AvatarLook, avatar},
    control::{Grouped, Off, Role as Kind, Said, control},
    icon::Icon,
    party_settings::{BUTTON, plain_button, role_color},
    settings::check_mark,
    surface::{FILL, scrollbar, sentence},
};
use super::{EXPLANATION, accept_button, buttons, name_field, title};
use crate::{
    commands::Command,
    model::{PickMark, PickRow, Picker},
    msg,
    theme::{
        Animated, TextRole, Tokens,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// A person or a role to pick.
const PICK_ROW: f32 = 40.0;
/// The height of the list of `picker`: its rows, up to as many as show
/// before it scrolls. The search narrows the rows and not the list, so
/// the dialog keeps its size while its field is typed into.
pub(super) fn pick_list(picker: &Picker) -> f32 {
    picker.rows.len().clamp(1, Picker::VISIBLE_ROWS) as f32 * PICK_ROW
}

/// People or roles to pick from: one press picks, or several rows are
/// ticked and saved.
pub(super) fn pick(tokens: &Tokens, model: &ShellModel, column: Column, picker: &Picker) -> Column {
    let visible = picker.visible();
    let height = pick_list(picker);
    let list: Element = if visible.is_empty() {
        Row::new()
            .id("pick-empty")
            .width(FILL)
            .height(height)
            .align_items(Alignment::Center)
            .justify(Justify::Center)
            .child(text(
                TextRole::Detail,
                tokens.text_muted,
                msg::prompt_no_such_name(),
            ))
            .into()
    } else {
        let mut rows = Column::new().width(FILL).arrows();
        for row in &visible {
            rows = rows.child(pick_row(tokens, model, picker.multiple(), row));
        }
        if visible.len() > Picker::VISIBLE_ROWS {
            ScrollVertical::new(rows)
                .scrollbar(scrollbar(tokens))
                .width(FILL)
                .height(height)
                .into()
        } else {
            Column::new().width(FILL).height(height).child(rows).into()
        }
    };

    let mut column = column
        .child(title(tokens, &picker.title()))
        .child(Spacer::new().height(6.0))
        .child(sentence(
            EXPLANATION,
            paragraph(
                TextRole::Detail,
                tokens.text_secondary,
                &picker.explanation(),
            )
            .id("prompt-body"),
        ))
        .child(Spacer::new().height(14.0));
    if picker.searchable() {
        column = column
            .child(name_field(
                tokens,
                model,
                Icon::Search,
                (msg::prompt_search_members(), msg::prompt_search_members()),
            ))
            .child(Spacer::new().height(10.0));
    }
    let ways_out = if picker.multiple() {
        buttons(
            tokens,
            model,
            accept_button(tokens, model, picker.accept_label()),
        )
    } else {
        // A press on a row is the pick: all that is left is not to.
        Row::new()
            .width(FILL)
            .height(BUTTON)
            .justify(Justify::End)
            .child(
                plain_button(tokens, "prompt-cancel", msg::common_cancel())
                    .on_click(model.command(Command::CancelPrompt)),
            )
    };
    column
        .child(Column::new().id("pick-list").width(FILL).child(list))
        .child(Spacer::new().height(20.0))
        .child(ways_out)
}

fn pick_row(tokens: &Tokens, model: &ShellModel, multiple: bool, row: &PickRow) -> Button {
    let mark: Element = match &row.mark {
        PickMark::Person(person) => avatar(tokens, person, AvatarLook::plain(24.0)).into(),
        PickMark::Role(color) => Row::new()
            .size(24.0, 24.0)
            .align_items(Alignment::Center)
            .justify(Justify::Center)
            .child(
                Rect::new(10.0, 10.0)
                    .rounded(5.0)
                    .background(role_color(tokens, *color)),
            )
            .into(),
    };
    let mut line = control(tokens)
        .role(if multiple {
            Kind::Checkbox
        } else {
            Kind::Choice
        })
        .id(format!("pick-row-{}", row.id))
        .width(FILL)
        .height(PICK_ROW)
        .padding_horizontal(8.0)
        .spacing(10.0)
        .rounded(tokens.row_hover.radius)
        .align_items(Alignment::Center)
        .child(mark)
        .child(text(TextRole::Body, tokens.text, &row.name).id(format!("pick-row-{}-name", row.id)))
        .child(Spacer::new().flex(1.0))
        .child(text(TextRole::Caption, tokens.text_muted, &row.detail));
    if multiple {
        line = line
            .checked(row.checked)
            .child(check_mark(tokens, row.checked));
        if row.checked {
            line = line.class("checked");
        }
    }
    if row.locked {
        line.opacity(0.45).off().class("locked")
    } else {
        let hover = tokens.row_hover.fill;
        line.hover_fill(hover)
            .on_click(model.command(Command::Pick(row.id)))
    }
}
