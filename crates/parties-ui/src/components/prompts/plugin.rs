//! The dialogs about a plugin: where it works, the question before it is
//! removed, and those about one that is added from a file.

mod adding;

use lurq::{
    components::{Button, Column, Row, ScrollVertical},
    layout::{Alignment, layout_kind::Justify},
    node::padding::Padding,
};

use super::super::{
    control::{Grouped, INERT, Said, Waits, control},
    icon::{Icon, icon},
    party_settings::{BUTTON, plain_button, primary_button},
    settings::switch,
    surface::{FILL, gap, scrollbar},
};
use super::{PADDING, TITLE, danger_button};
use crate::{
    commands::{Command, PluginCommand},
    model::{AdminChannel, PluginChannel, PluginChannels, PluginDialog, PluginRemoval},
    msg,
    theme::{
        TextRole, Tokens,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// These dialogs are wider than the others.
pub(super) const WIDTH: f32 = 516.0;
/// The most lines the title takes: the name in it is the plugin's own, and a
/// letter of it may be as wide as the line, in whatever font the system has
/// for it.
const TITLE_LINES: u32 = 3;
/// About how many characters of the title fit one line.
const TITLE_LINE_CHARS: usize = 44;
/// A channel and its switch.
const CHANNEL: f32 = 44.0;
/// How many channels show before the list scrolls: as many as the smallest
/// window has room for.
const CHANNELS_SHOWN: usize = 8;
/// Between the title of the dialog and the list, and under the list.
const LIST_GAPS: (f32, f32) = (10.0, 14.0);
/// The line about the channels nobody sees here, with the space over it.
const ELSEWHERE: (f32, f32) = (8.0, 17.0);
/// What removing means, with the space over it.
const MEANS: (f32, f32) = (6.0, 20.0);
/// "Keep its files", and the space under it.
const KEEP: (f32, f32) = (64.0, 8.0);

/// A name for what it shows.
pub(super) const fn name(dialog: &PluginDialog) -> &'static str {
    match dialog {
        PluginDialog::Channels(_) => "plugin-places",
        PluginDialog::Remove(_) => "plugin-removal",
        PluginDialog::Add(_) => "plugin-offered",
        PluginDialog::NotAdded(_) => "plugin-not-added",
    }
}

/// About how high the dialog is, with the lines its title takes.
pub(super) fn height(dialog: &PluginDialog) -> f32 {
    let lines = dialog.title().chars().count().div_ceil(TITLE_LINE_CHARS);
    let lines = lines.min(TITLE_LINES as usize) as f32;
    TITLE.max(lines * TextRole::HeadingPage.line()) + under_title(dialog)
}

fn under_title(dialog: &PluginDialog) -> f32 {
    match dialog {
        PluginDialog::Channels(channels) => {
            let elsewhere = if channels.elsewhere {
                ELSEWHERE.0 + ELSEWHERE.1
            } else {
                0.0
            };
            LIST_GAPS.0 + list_height(channels) + elsewhere + LIST_GAPS.1 + BUTTON
        }
        PluginDialog::Remove(_) => MEANS.0 + MEANS.1 + KEEP.0 + KEEP.1 + BUTTON,
        PluginDialog::Add(offered) => adding::offered_height(offered),
        PluginDialog::NotAdded(failed) => adding::not_added_height(failed),
    }
}

fn list_height(channels: &PluginChannels) -> f32 {
    channels.channels.len().clamp(1, CHANNELS_SHOWN) as f32 * CHANNEL
}

/// What the dialog says, over its [`foot`].
pub(super) fn content(
    tokens: &Tokens,
    model: &ShellModel,
    column: Column,
    dialog: &PluginDialog,
) -> Column {
    let sides = Padding::new().left(PADDING).top(PADDING).right(PADDING);
    let column = column.padding_custom(sides.bottom(0.0));
    // The name of a plugin may be longer than one line. What the lines have no
    // room for is still in the name that assistive technology reads.
    let title = paragraph(TextRole::HeadingPage, tokens.text, &dialog.title())
        .max_lines(TITLE_LINES)
        .id("prompt-title")
        .flex_shrink(1.0);
    let column = column.child(
        Row::new()
            .width(FILL)
            .min_height(TITLE)
            .align_items(Alignment::Center)
            .child(title),
    );
    match dialog {
        PluginDialog::Channels(channels) => where_it_works(tokens, model, column, channels),
        PluginDialog::Remove(removal) => removing(tokens, model, column, removal),
        PluginDialog::Add(offered) => adding::offered(tokens, column, offered),
        PluginDialog::NotAdded(failed) => adding::not_added(tokens, column, failed),
    }
}

/// The buttons of the dialog. They are apart from the rest, which scrolls over
/// them where the window has no room for all of it: how many lines the texts
/// of a plugin make nobody knows before they are laid out.
pub(in crate::components) fn foot(
    tokens: &Tokens,
    model: &ShellModel,
    dialog: &PluginDialog,
) -> Column {
    let (over, buttons) = match dialog {
        PluginDialog::Channels(_) => (LIST_GAPS.1, vec![done(tokens, model)]),
        PluginDialog::Remove(removal) => (KEEP.1, removing_buttons(tokens, model, removal)),
        PluginDialog::Add(offered) => {
            let buttons = adding::offered_buttons(tokens, model, offered);
            (adding::OVER_BUTTONS, buttons)
        }
        PluginDialog::NotAdded(failed) => {
            let buttons = adding::not_added_buttons(tokens, model, failed);
            (adding::OVER_BUTTONS, buttons)
        }
    };
    let row = Row::new()
        .width(FILL)
        .height(BUTTON)
        .spacing(8.0)
        .justify(Justify::End)
        .with_children(buttons);
    let around = Padding::new().left(PADDING).right(PADDING);
    Column::new()
        .width(FILL)
        .padding_custom(around.top(over).bottom(PADDING))
        .child(row)
}

fn done(tokens: &Tokens, model: &ShellModel) -> Button {
    primary_button(tokens, "plugin-channels-done", None, msg::common_done())
        .on_click(model.command(Command::CancelPrompt))
}

fn where_it_works(
    tokens: &Tokens,
    model: &ShellModel,
    column: Column,
    channels: &PluginChannels,
) -> Column {
    let mut rows = Column::new().width(FILL).arrows();
    for channel in &channels.channels {
        rows = rows.child(channel_row(tokens, model, channel));
    }
    let list = Column::new().id("plugin-channel-list").width(FILL);
    let list = if channels.channels.is_empty() {
        let none = msg::plugins_channels_none();
        list.min_height(CHANNEL)
            .justify(Justify::Center)
            .child(text(TextRole::Detail, tokens.text_muted, none))
    } else if channels.channels.len() > CHANNELS_SHOWN {
        list.child(
            ScrollVertical::new(rows)
                .scrollbar(scrollbar(tokens))
                .width(FILL)
                .height(list_height(channels)),
        )
    } else {
        list.child(rows)
    };
    let elsewhere = channels.elsewhere.then(|| {
        let words = msg::plugins_channels_elsewhere_text();
        paragraph(TextRole::Caption, tokens.text_muted, words)
            .id("plugin-channels-elsewhere")
            .min_height(ELSEWHERE.1)
    });
    column
        .child(gap(LIST_GAPS.0))
        .child(list)
        .with_children(elsewhere.is_some().then(|| gap(ELSEWHERE.0)))
        .with_children(elsewhere)
}

fn channel_row(tokens: &Tokens, model: &ShellModel, row: &PluginChannel) -> Button {
    let (glyph, id) = match row.channel {
        AdminChannel::Voice(room) => (Icon::Speaker, room.0),
        AdminChannel::Text(channel) => (Icon::Hash, channel.0),
    };
    let set = PluginCommand::SetChannel {
        channel: row.channel,
        on: !row.on,
    };
    let line = control(tokens)
        .switched(row.on)
        .called(&row.name)
        .id(format!("plugin-channel-{id}"))
        .width(FILL)
        .height(CHANNEL)
        .spacing(12.0)
        .align_items(Alignment::Center)
        .on_click(model.command(Command::Plugins(set)))
        .child(icon(glyph, 16.0, tokens.text_muted))
        .child(text(TextRole::Label, tokens.text, &row.name).flex(1.0))
        .child(switch(tokens, row.on));
    if row.on { line.class("on") } else { line }
}

/// The question, which stays until the party has answered.
fn removing(
    tokens: &Tokens,
    model: &ShellModel,
    column: Column,
    removal: &PluginRemoval,
) -> Column {
    let hint = removal.files.as_deref().map_or_else(
        || msg::plugins_keep_files_hint_unknown().to_owned(),
        msg::plugins_keep_files_hint,
    );
    let keep = control(tokens)
        .switched(removal.keep_files)
        .id("plugin-keep-files")
        .width(FILL)
        .min_height(KEEP.0)
        .spacing(12.0)
        .align_items(Alignment::Center)
        .child(
            Column::new()
                .flex(1.0)
                .spacing(1.0)
                .child(text(
                    TextRole::Label,
                    tokens.text,
                    msg::plugins_keep_files(),
                ))
                .child(paragraph(TextRole::Caption, tokens.text_muted, &hint)),
        )
        .child(switch(tokens, removal.keep_files));
    let keep = if removal.keep_files {
        keep.class("on")
    } else {
        keep
    };
    let keep = if removal.removing {
        keep.waits()
    } else {
        let other = PluginCommand::KeepFiles(!removal.keep_files);
        keep.on_click(model.command(Command::Plugins(other)))
    };
    let means = paragraph(
        TextRole::Detail,
        tokens.text_secondary,
        msg::plugins_remove_text(),
    );
    column
        .child(gap(MEANS.0))
        .child(means.id("prompt-body").min_height(MEANS.1))
        .child(keep)
}

fn removing_buttons(tokens: &Tokens, model: &ShellModel, removal: &PluginRemoval) -> Vec<Button> {
    let accept = danger_button(tokens, "prompt-accept", msg::common_remove());
    let accept = if removal.removing {
        accept.opacity(INERT).waits()
    } else {
        accept.on_click(model.command(Command::AcceptPrompt))
    };
    vec![way_out(tokens, model, msg::common_cancel()), accept]
}

/// The keyboard starts here.
fn way_out(tokens: &Tokens, model: &ShellModel, label: &str) -> Button {
    plain_button(tokens, "prompt-cancel", label)
        .autofocus(true)
        .on_click(model.command(Command::CancelPrompt))
}
