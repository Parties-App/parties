//! The question before a plugin from a file is sent to the party, and what is
//! said when that did not work.

use lurq::{
    components::{Button, Column, ScrollVertical},
    layout::layout_kind::Justify,
    node::padding::Padding,
};

use super::{
    super::super::{
        control::{INERT, Off},
        party_plugins::ability_row,
        party_settings::{BUTTON, plain_button, primary_button},
        surface::{FILL, gap, scrollbar},
    },
    foot,
};
use crate::{
    commands::{Command, PluginCommand},
    model::{AddNext, PluginNotAdded, PluginOffered, Press},
    msg,
    theme::{
        Animated, TextRole, Tokens,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// An ability with one line about it.
const ABILITY: f32 = 48.0;
/// How high the abilities are before they scroll: the smallest window has the
/// question over them and the buttons under them as well.
const ABILITIES_MOST: f32 = 6.0 * ABILITY;
/// The space over what stands under the title, over the abilities' heading,
/// over the abilities, over the last line and over the buttons.
const GAPS: [f32; 5] = [6.0, 16.0, 4.0, 12.0, 20.0];
/// Between the abilities and the edge of the dialog, where the scrollbar goes.
const BAR: f32 = 12.0;
/// About how many characters of a text fit one line.
const LINE_CHARS: usize = 68;

fn lines(content: &str) -> f32 {
    let lines = content.chars().count().div_ceil(LINE_CHARS).max(1);
    lines as f32 * TextRole::Detail.line()
}

/// About how high the question is under its title.
pub(super) fn offered_height(offered: &PluginOffered) -> f32 {
    let abilities = offered.abilities.len().max(1) as f32 * ABILITY;
    GAPS.iter().sum::<f32>()
        + lines(&offered.about)
        + TextRole::LabelStrong.line()
        + abilities.min(ABILITIES_MOST)
        + TextRole::Detail.line()
        + BUTTON
}

pub(super) fn not_added_height(failed: &PluginNotAdded) -> f32 {
    GAPS[0] + lines(&failed.text) + GAPS[4] + BUTTON
}

pub(super) fn offered(
    tokens: &Tokens,
    model: &ShellModel,
    column: Column,
    offered: &PluginOffered,
) -> Column {
    let label = if offered.is_update {
        msg::plugins_approve_and_update()
    } else {
        msg::plugins_approve_and_add()
    };
    let accept = primary_button(tokens, "prompt-accept", None, label);
    let accept = if offered.approves {
        let approve = PluginCommand::ApproveFile(offered.number);
        accept.on_click(model.command(Command::Plugins(approve)))
    } else {
        accept.opacity(INERT).off()
    };
    let detail = |words: &str| paragraph(TextRole::Detail, tokens.text_secondary, words);
    let heading = text(
        TextRole::LabelStrong,
        tokens.text,
        msg::plugins_will_be_able(),
    );
    column
        .child(gap(GAPS[0]))
        .child(detail(&offered.about).id("prompt-body"))
        .child(gap(GAPS[1]))
        .child(heading)
        .child(gap(GAPS[2]))
        .child(abilities(tokens, offered))
        .child(gap(GAPS[3]))
        .child(detail(msg::plugins_trust()).id("plugin-trust"))
        .child(gap(GAPS[4]))
        .child(
            foot()
                // The keyboard starts at the way out.
                .child(way_out(tokens, model, msg::common_cancel()))
                .child(accept),
        )
}

fn way_out(tokens: &Tokens, model: &ShellModel, label: &str) -> Button {
    plain_button(tokens, "prompt-cancel", label)
        .autofocus(true)
        .on_click(model.command(Command::CancelPrompt))
}

fn abilities(tokens: &Tokens, offered: &PluginOffered) -> Column {
    let list = Column::new().id("plugin-offered-may").width(FILL);
    if offered.abilities.is_empty() {
        let nothing = msg::plugins_may_nothing();
        let nothing = paragraph(TextRole::Body, tokens.text_secondary, nothing);
        return list
            .min_height(ABILITY)
            .justify(Justify::Center)
            .child(nothing.id("plugin-offered-nothing"));
    }
    let rows = offered.abilities.iter().enumerate();
    let rows = Column::new()
        .width(FILL)
        .padding_custom(Padding::new().right(BAR))
        .with_children(rows.map(|(place, ability)| {
            ability_row(tokens, ability).id(format!("plugin-offered-may-{place}"))
        }));
    list.child(
        ScrollVertical::new(rows)
            .scrollbar(scrollbar(tokens))
            .id("plugin-offered-scroll")
            .describe("a11y_name", msg::plugins_will_be_able())
            .width(FILL)
            .max_height(ABILITIES_MOST)
            // A stop of Tab: the arrows scroll it, and one ability may be
            // higher than what shows.
            .tab_index(0)
            .focusable(true)
            .focus_on_press(false)
            .ringed(tokens.focus_ring),
    )
}

pub(super) fn not_added(
    tokens: &Tokens,
    model: &ShellModel,
    column: Column,
    failed: &PluginNotAdded,
) -> Column {
    let does = |command| model.command(Command::Plugins(command));
    let next = match failed.next {
        AddNext::Nothing => None,
        AddNext::AnotherFile => {
            let label = msg::plugins_choose_another();
            let another = PluginCommand::ChooseAnotherFile(failed.number);
            Some(
                primary_button(tokens, "plugin-choose-another", None, label)
                    .on_click(does(another)),
            )
        }
        AddNext::Again(press) => {
            let again = primary_button(tokens, "plugin-add-again", None, msg::common_try_again());
            Some(match press {
                Press::Acts => again.on_click(does(PluginCommand::AddAgain(failed.number))),
                Press::Waits | Press::Rests => again.opacity(INERT).off(),
            })
        }
    };
    column
        .child(gap(GAPS[0]))
        .child(paragraph(TextRole::Detail, tokens.text_secondary, &failed.text).id("prompt-body"))
        .child(gap(GAPS[4]))
        .child(
            foot()
                .child(way_out(tokens, model, msg::common_close()))
                .with_children(next),
        )
}
