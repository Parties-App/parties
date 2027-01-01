//! Adding a plugin from a file: the button in the head of the page, and what
//! is on its way over both cards.

use std::sync::{Mutex, PoisonError};

use lurq::{
    app::ctx::Ctx,
    components::{Button, Column, Row},
    core::ElementRef,
    layout::Alignment,
};

use super::super::{
    control::{INERT, Off, Role, Said, Waits, control},
    icon::{Icon, icon},
    party_settings::{BUTTON, plain_button},
    picture_viewing::progress_line,
    surface::{FILL, gap, surfaced},
};
use super::does;
use crate::{
    commands::PluginCommand,
    model::{PartyPlugins, PluginOnItsWay, Press},
    msg,
    theme::{
        Animated, TextRole, Tokens,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// The height of "Stop".
const STOP: f32 = 34.0;
/// The most lines the name of a plugin or of its file takes.
const NAME_LINES: u32 = 2;

/// Where the keyboard is, and where it goes when what it was on leaves. The
/// button is in the head of the page, which the settings draw.
#[derive(Clone, Default)]
pub(in crate::components) struct AddPlace {
    button: ElementRef,
}

/// "Add from a file", for the owner. It keeps the keyboard while one is on its
/// way: the dialogs give it back to where it was.
pub(in crate::components) fn button(
    tokens: &Tokens,
    model: &ShellModel,
    place: &AddPlace,
) -> Option<Button> {
    let plugins = model.plugins();
    if !plugins.is_owner {
        return None;
    }
    let add = surfaced!(
        control(tokens)
            .ref_element(place.button.clone())
            .id("plugins-add-from-file")
            .height(BUTTON)
            .padding_horizontal(14.0)
            .spacing(8.0)
            .align_items(Alignment::Center)
            .hover_tint(tokens.control_hover.fill),
        tokens.control
    )
    .child(icon(Icon::File, 16.0, tokens.text_secondary))
    .child(text(
        TextRole::Label,
        tokens.text,
        msg::plugins_add_from_file(),
    ));
    Some(match plugins.adds {
        Press::Acts => add.on_click(does(model, PluginCommand::AddFromFile)),
        Press::Waits => add.opacity(INERT).waits(),
        Press::Rests => add.opacity(INERT).off(),
    })
}

/// "Stop", which leaves while the keyboard may be on it.
pub(super) struct Stop {
    button: ElementRef,
    /// It had the keyboard as it left, and a dialog came in its place: the
    /// keyboard is to go on from "Add from a file" once that is closed.
    owes: Mutex<bool>,
}

impl Stop {
    pub(super) fn new() -> Self {
        Self {
            button: ElementRef::new(),
            owes: Mutex::new(false),
        }
    }

    /// Hands the keyboard on when "Stop" has it and is not there any more.
    pub(super) fn follow(
        &self,
        ctx: &Ctx,
        place: &AddPlace,
        plugins: &PartyPlugins,
        a_dialog_is_open: bool,
    ) {
        let on_its_way = plugins.on_its_way.as_ref();
        let is_there = on_its_way.is_some_and(|adding| adding.step.stops());
        let mut owes = self.owes.lock().unwrap_or_else(PoisonError::into_inner);
        *owes |= !is_there && self.button.focus_signal().get_untracked();
        if *owes && !a_dialog_is_open {
            *owes = false;
            ctx.focus(&place.button);
        }
    }
}

/// The notice over both cards.
pub(super) fn notice(
    tokens: &Tokens,
    model: &ShellModel,
    adding: &PluginOnItsWay,
    stop: &Stop,
) -> Row {
    // Whoever does not see it is told of each step as it begins, and not of
    // every percent.
    let step = Row::new()
        .id("plugin-adding-step")
        .width(FILL)
        .called(adding.step.begins())
        .describe("a11y_live", "polite")
        .child(text(
            TextRole::Caption,
            tokens.text_muted,
            &adding.step.text(),
        ));
    let name = paragraph(TextRole::LabelStrong, tokens.text, &adding.name)
        .max_lines(NAME_LINES)
        .id("plugin-adding-name");
    let mut says = Column::new().flex(1.0).spacing(4.0).child(name).child(step);
    if let Some(percent) = adding.step.line() {
        // Eight over the line, of which the column has four.
        says = says
            .child(gap(0.0))
            .child(progress_line(tokens, percent).id("plugin-adding-line"));
    }
    let stops = adding.step.stops().then(|| {
        plain_button(tokens, "plugin-adding-stop", msg::plugins_stop())
            .ref_element(stop.button.clone())
            .height(STOP)
            .on_click(does(model, PluginCommand::StopAdding(adding.number)))
    });
    surfaced!(
        Row::new()
            .role(Role::Status)
            .id("plugin-adding")
            .width(FILL)
            .padding_vertical(12.0)
            .padding_horizontal(16.0)
            .spacing(12.0)
            .align_items(Alignment::Center),
        tokens.block
    )
    .child(says)
    .with_children(stops)
}
