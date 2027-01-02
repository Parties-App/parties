//! The card with the plugins of the party.

use lurq::{
    components::{Button, Column, Rect, Row, ScrollVertical, Stack},
    core::ElementRef,
    layout::Alignment,
    node::{color::Color, padding::Padding},
};

use super::super::{
    author::author_picture,
    control::{Grouped, Role, Said, control},
    surface::{FILL, glass, scrollbar},
};
use super::does;
use crate::{
    commands::PluginCommand,
    model::{
        AuthorPicture, PartyPlugins, Picture, PluginPicture, PluginRow, PluginTone, PluginsState,
    },
    msg,
    theme::{
        Animated, TextRole, Tokens,
        tokens::RADIUS_CONTROL,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// The height of a plugin in the list, and of its sign.
const ROW: f32 = 56.0;
const SIGN: f32 = 34.0;
/// How many plugins the outline of a list that is on its way has.
const OUTLINED: usize = 3;

/// The sign of a plugin: its face, and the symbol of plugins without one.
pub(in crate::components) fn sign(
    tokens: &Tokens,
    icon: Option<&Picture>,
    size: f32,
) -> lurq::node::Element {
    let picture = PluginPicture {
        icon: icon.cloned(),
        is_gone: false,
    };
    author_picture(tokens, &AuthorPicture::Plugin(picture), size)
}

/// `outline`: the list takes so long that its place is drawn.
pub(super) fn card(
    tokens: &Tokens,
    model: &ShellModel,
    plugins: &PartyPlugins,
    current: &ElementRef,
    outline: bool,
) -> Stack {
    let heading = Row::new()
        .width(FILL)
        .padding_custom(Padding::new().top(4.0).right(10.0).bottom(6.0).left(10.0))
        .child(text(
            TextRole::CaptionStrong,
            tokens.text_muted,
            msg::plugins_installed(),
        ));
    let content = Column::new()
        .width(FILL)
        .padding_vertical(12.0)
        .padding_horizontal(8.0)
        .child(heading);
    let content = if plugins.state == PluginsState::Loading {
        let rows = Column::new()
            .id("plugins-loading")
            .role(Role::Status)
            .called(msg::plugins_installed())
            .width(FILL)
            .spacing(2.0);
        let outlined = (0..OUTLINED).map(|_| outlined_row(tokens));
        content.with_children(outline.then(|| rows.with_children(outlined)))
    } else if plugins.rows.is_empty() {
        content.child(
            Row::new().width(FILL).padding_horizontal(10.0).child(
                paragraph(TextRole::Body, tokens.text_secondary, plugins.none_text())
                    .id("plugins-none")
                    .flex_shrink(1.0),
            ),
        )
    } else {
        let shown = plugins.chosen.as_ref().map(|chosen| chosen.id.as_str());
        let rows = plugins.rows.iter().enumerate().map(|(place, row)| {
            if shown == Some(row.id.as_str()) {
                plugin_row(tokens, model, (place, row), true).ref_element(current.clone())
            } else {
                plugin_row(tokens, model, (place, row), false)
            }
        });
        content.child(
            Column::new()
                .id("plugins-rows")
                .width(FILL)
                .spacing(2.0)
                .arrows()
                .with_children(rows),
        )
    };
    glass(
        &tokens.panel_reading,
        ScrollVertical::new(content)
            .scrollbar(scrollbar(tokens))
            .width(FILL)
            .height(FILL),
    )
    .id("plugins-list")
    .height(FILL)
}

pub(super) const fn tone_color(tokens: &Tokens, tone: PluginTone) -> Color {
    match tone {
        PluginTone::Muted => tokens.text_muted,
        PluginTone::Warning => tokens.idle,
        PluginTone::Danger => tokens.danger_label,
    }
}

/// A plugin. How it stands is said in full where the list is narrow too, and
/// the row grows with it. The arrows choose as a press does: whichever row the
/// keyboard comes to is on show.
fn plugin_row(
    tokens: &Tokens,
    model: &ShellModel,
    (place, row): (usize, &PluginRow),
    current: bool,
) -> Button {
    let line = control(tokens)
        .role(Role::Choice)
        .chosen(current)
        .key(row.id.clone())
        .id(format!("plugin-row-{place}"))
        .width(FILL)
        .min_height(ROW)
        .padding_vertical(4.0)
        .padding_horizontal(10.0)
        .spacing(12.0)
        .align_items(Alignment::Center)
        .child(sign(tokens, row.icon.as_ref(), SIGN))
        .child(
            Column::new()
                .flex(1.0)
                .spacing(1.0)
                .child(text(TextRole::Label, tokens.text, &row.name).class("plugin-name"))
                .child(
                    paragraph(TextRole::Caption, tone_color(tokens, row.tone), &row.stands)
                        .class("plugin-stands"),
                ),
        )
        .on_click(does(model, PluginCommand::Select(row.id.clone())));
    let line = line.selectable(current, tokens.row_selected, tokens.row_hover.fill);
    if current {
        return line.class("current");
    }
    let (model, id) = (model.clone(), row.id.clone());
    line.on_focus(move || {
        model.dispatch(crate::commands::Command::Plugins(PluginCommand::Select(
            id.clone(),
        )));
    })
}

/// Where a plugin will stand.
fn outlined_row(tokens: &Tokens) -> Row {
    let bar = |width: f32| {
        Rect::new(width, 10.0)
            .rounded(5.0)
            .background(tokens.control.fill)
    };
    Row::new()
        .width(FILL)
        .height(ROW)
        .padding_horizontal(10.0)
        .spacing(12.0)
        .align_items(Alignment::Center)
        .child(
            Rect::new(SIGN, SIGN)
                .rounded(RADIUS_CONTROL)
                .background(tokens.control.fill),
        )
        .child(Column::new().spacing(8.0).child(bar(96.0)).child(bar(56.0)))
}
