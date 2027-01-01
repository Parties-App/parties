//! The card about the plugin that was chosen.

use lurq::{
    components::{Button, Column, Rect, Row, ScrollVertical, Stack},
    layout::Alignment,
    node::Element,
};

use super::super::{
    control::{INERT, Off, Role, Said, Waits, control},
    icon::{Icon, icon},
    party_settings::{plain_button, primary_button},
    profile_card::action,
    settings::switch,
    surface::{FILL, gap, glass, scrollbar},
};
use super::{does, list::sign, notices, title};
use crate::{
    commands::PluginCommand,
    model::{AbilitySign, PluginAbility, PluginDetail, PluginHead, Press},
    msg,
    theme::{
        TextRole, Tokens,
        typography::{fixed, paragraph, text},
    },
    view_model::ShellModel,
};

const SIGN: f32 = 48.0;
/// The space around what is in the card.
const PADDING: (f32, f32) = (24.0, 28.0);
/// A row of "What it may do", and the row of the channels.
const ROW: f32 = 48.0;

/// The card while no plugin is on show: there is none, or no list yet.
pub(super) fn none(tokens: &Tokens) -> Stack {
    glass(&tokens.panel_reading, Column::new().width(FILL))
        .id("plugin-detail")
        .height(FILL)
}

pub(super) fn card(
    tokens: &Tokens,
    model: &ShellModel,
    plugin: &PluginDetail,
    is_owner: bool,
    settings: Option<Column>,
) -> Stack {
    let mut content = Column::new()
        .width(FILL)
        .padding_vertical(PADDING.0)
        .padding_horizontal(PADDING.1)
        .child(head(tokens, model, plugin));
    if !is_owner {
        let only = msg::plugins_manage_only();
        content = content.child(gap(16.0)).child(
            paragraph(TextRole::Body, tokens.text_secondary, only).id("plugins-manage-only"),
        );
    }
    for (place, notice) in plugin.notices.iter().enumerate() {
        let over = if place == 0 { 18.0 } else { notices::APART };
        let notice = notices::of_plugin(tokens, (place, notice));
        content = content.child(gap(over)).child(notice);
    }
    if let Some(abilities) = &plugin.abilities {
        // A line parts them from the head; something said between them does
        // that too.
        let parted = if is_owner && plugin.notices.is_empty() {
            rule(tokens, 18.0, 14.0).into()
        } else {
            Element::from(gap(18.0))
        };
        content = content
            .child(parted)
            .child(title(tokens, msg::plugins_may()))
            .child(gap(4.0))
            .child(may(tokens, abilities));
    }
    content = content
        .child(rule(tokens, 12.0, 6.0))
        .child(channels(tokens, model, plugin));
    if let Some(settings) = settings {
        content = content
            .child(rule(tokens, 6.0, 14.0))
            .child(title(tokens, msg::plugins_settings()))
            .child(gap(4.0))
            .child(settings);
    }
    content = content
        .child(rule(tokens, 6.0, 14.0))
        .child(title(tokens, msg::plugins_uses()))
        .child(gap(2.0))
        .child(uses(tokens, model, plugin));
    // Another plugin starts at the top.
    let scroll = ScrollVertical::new(content)
        .scrollbar(scrollbar(tokens))
        .key(plugin.id.clone())
        .width(FILL)
        .height(FILL);
    glass(&tokens.panel_reading, scroll)
        .id("plugin-detail")
        .height(FILL)
}

/// A hairline with space above and below it.
fn rule(tokens: &Tokens, above: f32, below: f32) -> Column {
    Column::new()
        .width(FILL)
        .child(gap(above))
        .child(Rect::new(FILL, 1.0).background(tokens.hairline))
        .child(gap(below))
}

fn head(tokens: &Tokens, model: &ShellModel, plugin: &PluginDetail) -> Row {
    let line = |id: &str, words: &str| {
        let words = (!words.is_empty()).then_some(words)?;
        Some(paragraph(TextRole::Detail, tokens.text_secondary, words).id(id))
    };
    let words = Column::new()
        .flex(1.0)
        .spacing(2.0)
        .child(paragraph(TextRole::HeadingPage, tokens.text, &plugin.name).id("plugin-title"))
        .with_children(line("plugin-summary", &plugin.summary))
        .with_children(line("plugin-version", &plugin.version));
    let row = Row::new()
        .width(FILL)
        .spacing(14.0)
        .align_items(Alignment::Center)
        .child(sign(tokens, plugin.icon.as_ref(), SIGN))
        .child(words);
    row.with_children(due(tokens, model, plugin))
}

/// The switch, or the button that is due.
fn due(tokens: &Tokens, model: &ShellModel, plugin: &PluginDetail) -> Option<Button> {
    match &plugin.head {
        PluginHead::Switch { on, press } => {
            let word = if *on {
                msg::plugins_switch_on()
            } else {
                msg::plugins_switch_off()
            };
            let line = control(tokens)
                .switched(*on)
                .called(&plugin.name)
                .id("plugin-switch")
                .min_height(24.0)
                .spacing(14.0)
                .align_items(Alignment::Center)
                .child(fixed(TextRole::Label, tokens.text_secondary, word))
                .child(switch(tokens, *on));
            let line = if *on { line.class("on") } else { line };
            let turn = PluginCommand::Turn {
                plugin: plugin.id.clone(),
                on: !on,
            };
            Some(pressed(model, line, *press, turn))
        }
        PluginHead::Approve {
            approval,
            turns_on,
            press,
        } => {
            let label = if *turns_on {
                msg::plugins_approve_new()
            } else {
                msg::plugins_approve_update()
            };
            let approve = PluginCommand::Approve {
                approval: approval.clone(),
                turns_on: *turns_on,
            };
            let button = primary_button(tokens, "plugin-approve", None, label);
            Some(pressed(model, button, *press, approve))
        }
        PluginHead::Nothing => None,
    }
}

/// `button` as it is now: it does something, waits for what it did, or has
/// nothing to do.
fn pressed(model: &ShellModel, button: Button, press: Press, command: PluginCommand) -> Button {
    match press {
        Press::Acts => button.on_click(does(model, command)),
        Press::Waits => button.opacity(INERT).waits(),
        Press::Rests => button.opacity(INERT).off(),
    }
}

/// A button that rests unless it is `open`.
fn if_open(model: &ShellModel, button: Button, open: bool, command: PluginCommand) -> Button {
    let press = if open { Press::Acts } else { Press::Rests };
    pressed(model, button, press, command)
}

fn may(tokens: &Tokens, abilities: &[PluginAbility]) -> Column {
    let list = Column::new().id("plugin-may").width(FILL);
    if abilities.is_empty() {
        let nothing = msg::plugins_may_nothing();
        return list.child(
            paragraph(TextRole::Body, tokens.text_secondary, nothing).id("plugin-may-nothing"),
        );
    }
    let rows = abilities.iter().enumerate();
    list.with_children(
        rows.map(|(place, ability)| ability_row(tokens, ability).id(format!("plugin-may-{place}"))),
    )
}

const fn glyph(sign: AbilitySign) -> Icon {
    match sign {
        AbilitySign::Internet => Icon::Globe,
        AbilitySign::Play => Icon::Speaker,
        AbilitySign::Commands | AbilitySign::Write => Icon::Chat,
        AbilitySign::Read => Icon::Watching,
        AbilitySign::Hear => Icon::Ear,
        AbilitySign::Files => Icon::Folder,
        AbilitySign::Unknown => Icon::Warning,
    }
}

pub(in crate::components) fn ability_row(tokens: &Tokens, ability: &PluginAbility) -> Row {
    let new = ability.is_new.then(|| {
        fixed(TextRole::Caption, tokens.idle, msg::plugins_may_new()).class("plugin-may-new")
    });
    Row::new()
        .role(Role::Group)
        .width(FILL)
        .min_height(ROW)
        .padding_vertical(4.0)
        .spacing(14.0)
        .align_items(Alignment::Center)
        .child(icon(glyph(ability.sign), 20.0, tokens.text_secondary))
        .child(
            Column::new()
                .flex(1.0)
                .spacing(1.0)
                .child(paragraph(TextRole::Label, tokens.text, &ability.what))
                .child(paragraph(
                    TextRole::Caption,
                    tokens.text_muted,
                    &ability.means,
                )),
        )
        .with_children(new)
}

fn channels(tokens: &Tokens, model: &ShellModel, plugin: &PluginDetail) -> Row {
    let button = plain_button(tokens, "plugin-channels", msg::plugins_choose_channels());
    let choose = PluginCommand::ChooseChannels(plugin.id.clone());
    Row::new()
        .width(FILL)
        .min_height(ROW)
        .padding_vertical(6.0)
        .spacing(24.0)
        .align_items(Alignment::Center)
        .child(
            Column::new()
                .flex(1.0)
                .spacing(1.0)
                .child(text(TextRole::Label, tokens.text, msg::plugins_channels()))
                .child(
                    paragraph(TextRole::Caption, tokens.text_muted, &plugin.channels)
                        .id("plugin-channels-hint"),
                ),
        )
        .child(if_open(model, button, plugin.channels_open, choose))
}

fn uses(tokens: &Tokens, model: &ShellModel, plugin: &PluginDetail) -> Row {
    let remove = plugin.removes.map(|open| {
        let button = action(
            tokens,
            "plugin-remove",
            Icon::Trash,
            msg::common_remove(),
            true,
        );
        let ask = PluginCommand::AskRemove(plugin.id.clone());
        if_open(model, button, open, ask)
    });
    Row::new()
        .width(FILL)
        .spacing(24.0)
        .align_items(Alignment::Center)
        .child(
            paragraph(TextRole::Body, tokens.text_secondary, &plugin.uses)
                .id("plugin-uses")
                .flex(1.0),
        )
        .with_children(remove)
}
