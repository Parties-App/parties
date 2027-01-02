//! The button "Activities" in the head of a voice channel, and its menu: what
//! runs in the channel, and what can be started there.

use lurq::{
    app::{component::Component, ctx::Ctx, events::MouseEvent},
    components::{Button, Column, Placement, Row, ScrollVertical, Stack},
    core::ElementRef,
    layout::{Alignment, layout_kind::Justify},
    node::{Element, padding::Padding},
};

use super::super::{
    control::{Grouped, Role, Said, Waits, control, hangs, stop},
    icon::{Icon, icon},
    menu_below,
    party_plugins::sign,
    surface::{FILL, glass, scrollbar, surfaced},
    tokens,
};
use crate::{
    commands::{ActivityCommand, Command},
    model::{ActivityMenu, ActivityRef, ActivityRow, ActivityStanding},
    msg,
    theme::{
        Animated, TextRole, Tokens,
        tokens::RADIUS_CONTROL,
        typography::{fixed, text},
    },
    view_model::ShellModel,
};

/// Height of the button in the head.
const BUTTON: f32 = 34.0;
const MENU_WIDTH: f32 = 380.0;
const MENU_PADDING: f32 = 8.0;
/// The title of the menu and the line under it, with what is around them.
const HEAD: f32 = 8.0 + TextRole::Title.line() + 2.0 + TextRole::Caption.line() + 10.0;
const ROW: f32 = 60.0;
/// The rows the menu shows before it scrolls.
const VISIBLE_ROWS: f32 = 6.0;
const SIGN: f32 = 40.0;
/// The button of a row.
const START: (f32, f32) = (68.0, 32.0);
/// What the menu leaves free of the canvas, above and below together.
const AROUND: f32 = 24.0;

/// The button and its menu. It is only built where the channel offers
/// something ([`ShellModel::offers_activities`]).
pub(in crate::components) struct ActivitiesButton {
    anchor: ElementRef,
}

#[derive(Clone, PartialEq)]
pub(in crate::components) struct ActivitiesButtonProps {
    pub model: ShellModel,
    /// The height of the canvas the menu hangs over.
    pub canvas: f32,
}

impl Component for ActivitiesButton {
    type Props = ActivitiesButtonProps;

    fn create(_ctx: &mut Ctx) -> Self {
        Self {
            anchor: ElementRef::new(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let ActivitiesButtonProps { model, canvas } = ctx.props::<ActivitiesButtonProps>().clone();
        let menu = model.activity_menu();
        let button = button(&tokens, &model, menu.is_some()).ref_element(self.anchor.clone());
        Stack::new().child(button).with_children(menu.map(|menu| {
            hangs(
                ctx,
                &model,
                self.anchor.clone(),
                model.activity_menu_signal(),
                menu_below(&tokens, activity_menu(&tokens, &model, &menu, canvas)),
            )
            .placement(Placement::BottomEnd)
            .offset(0.0, 4.0)
        }))
    }
}

/// A press on the button is none beside the menu that hangs from it: it closes
/// the menu the way the toolkit does.
fn button(tokens: &Tokens, model: &ShellModel, is_open: bool) -> Button {
    let model = model.clone();
    let button = control(tokens)
        .id("room-activities")
        .expanded(is_open)
        .height(BUTTON)
        .padding_horizontal(10.0)
        .spacing(8.0)
        .align_items(Alignment::Center)
        .on_click(move |event: MouseEvent| {
            model.pressed(&event);
            let open = model.activity_menu_signal();
            if open.get_untracked() {
                open.set(false);
            } else {
                model.dispatch(Command::Activities(ActivityCommand::OpenMenu));
            }
        });
    let (button, color) = if is_open {
        (surfaced!(button, tokens.tile_on).class("on"), tokens.text)
    } else {
        let hover = tokens.row_hover.fill;
        let button = button.rounded(RADIUS_CONTROL).hover_fill(hover);
        (button, tokens.text_secondary)
    };
    button
        .child(icon(Icon::Activities, 18.0, color))
        .child(fixed(TextRole::Label, color, msg::activities_title()))
}

fn activity_menu(tokens: &Tokens, model: &ShellModel, menu: &ActivityMenu, canvas: f32) -> Stack {
    let hint = msg::activities_hint(&menu.name);
    let hint = text(TextRole::Caption, tokens.text_muted, &hint);
    let head = Column::new()
        .width(FILL)
        .height(HEAD)
        .padding_custom(Padding::new().top(8.0).right(10.0).bottom(10.0).left(10.0))
        .spacing(2.0)
        .child(text(TextRole::Title, tokens.text, msg::activities_title()))
        .child(hint);
    let around = MENU_PADDING * 2.0 + HEAD;
    let height = menu.rows.len() as f32 * ROW;
    let shown = height
        .min(VISIBLE_ROWS * ROW)
        .min(canvas - AROUND - around)
        .max(ROW);
    let scrolls = height > shown;
    let mut rows = Column::new()
        .width(FILL)
        .menu_arrows()
        .called(msg::activities_title());
    for row in &menu.rows {
        let mut line = activity_row(tokens, model, menu, row);
        if scrolls && !has_stop(row) {
            line = reached(tokens, line);
        }
        rows = rows.child(line);
    }
    let rows: Element = if scrolls {
        ScrollVertical::new(rows)
            .id("activity-rows")
            .scrollbar(scrollbar(tokens))
            .width(FILL)
            .height(shown)
            .into()
    } else {
        rows.into()
    };
    let content = Column::new()
        .width(FILL)
        .padding(MENU_PADDING)
        .child(head)
        .child(rows);
    // A popup is measured without a height limit, so the glass needs its
    // height spelled out.
    glass(&tokens.menu, content)
        .id("activity-menu")
        .width(MENU_WIDTH)
        .height(around + shown)
}

/// Whether the keyboard has a stop in the row: its button, or the place of it.
fn has_stop(row: &ActivityRow) -> bool {
    row.standing == ActivityStanding::Starting || row.standing.starts() || row.can_open
}

/// A row with nothing to press, which the keyboard brings into view where not
/// all of them show.
fn reached(tokens: &Tokens, row: Row) -> Row {
    row.role(Role::MenuItem)
        .tab_index(0)
        .focusable(true)
        .focus_on_press(false)
        .rounded(RADIUS_CONTROL)
        .ringed(tokens.focus_ring)
}

/// What tells a row from the others: what runs by its own number, what can be
/// started by its plugin.
fn row_id(row: &ActivityRow) -> String {
    match row.activity {
        Some(activity) => format!("activity-row-{activity}"),
        None => format!("activity-row-{}", row.plugin),
    }
}

fn activity_row(
    tokens: &Tokens,
    model: &ShellModel,
    menu: &ActivityMenu,
    row: &ActivityRow,
) -> Row {
    let (sign_color, line_color) = match row.standing {
        ActivityStanding::Runs => (tokens.accent, tokens.accent_text),
        ActivityStanding::Failed => (tokens.text_secondary, tokens.danger_label),
        ActivityStanding::CanStart | ActivityStanding::Starting | ActivityStanding::CannotStart => {
            (tokens.text_secondary, tokens.text_muted)
        }
    };
    let picture: Element = match &row.picture {
        Some(picture) => sign(tokens, Some(picture), SIGN),
        None => surfaced!(Row::new(), tokens.control)
            .size(SIGN, SIGN)
            .rounded(RADIUS_CONTROL)
            .align_items(Alignment::Center)
            .justify(Justify::Center)
            .child(icon(Icon::Puzzle, 20.0, sign_color))
            .into(),
    };
    let id = row_id(row);
    let line = text(TextRole::Caption, line_color, &row.line).id(format!("{id}-line"));
    Row::new()
        .key(id.clone())
        .width(FILL)
        .height(ROW)
        .padding_horizontal(10.0)
        .spacing(12.0)
        .align_items(Alignment::Center)
        .child(picture)
        .child(
            Column::new()
                .flex(1.0)
                .spacing(2.0)
                .child(text(TextRole::BodyStrong, tokens.text, &row.name))
                .child(line),
        )
        .with_children(start_button(tokens, model, menu, row, &id))
        .id(id)
}

/// "Start", or "Open" for what runs. While the party is asked nothing is drawn in its place, but what
/// pressed it by a key still stands there.
fn start_button(
    tokens: &Tokens,
    model: &ShellModel,
    menu: &ActivityMenu,
    row: &ActivityRow,
    id: &str,
) -> Option<Button> {
    if !has_stop(row) {
        return None;
    }
    let is_starting = row.standing == ActivityStanding::Starting;
    let opens = (row.activity.filter(|_| row.can_open)).map(|id| ActivityRef {
        party: menu.party,
        id,
    });
    let name = match opens {
        Some(_) => msg::activities_open_named(&row.name),
        None if is_starting => row.line.clone(),
        None => msg::activities_start_named(&row.name),
    };
    let place = |button: Button| {
        button
            .id(format!(
                "{id}-{}",
                if opens.is_some() { "open" } else { "start" }
            ))
            .role(Role::MenuItem)
            .called(&name)
            .size(START.0, START.1)
            .align_items(Alignment::Center)
            .justify(Justify::Center)
    };
    if is_starting {
        return Some(place(stop(tokens)).rounded(RADIUS_CONTROL).waits());
    }
    let (command, label) = match opens {
        Some(activity) => (ActivityCommand::Open(activity), msg::activities_open()),
        None => {
            let start = ActivityCommand::Start {
                party: menu.party,
                room: menu.room,
                plugin: row.plugin.clone(),
            };
            (start, msg::activities_start())
        }
    };
    let hover = tokens.control_hover.fill;
    let button = place(control(tokens))
        .hover_tint(hover)
        .on_click(model.command(Command::Activities(command)));
    let label = fixed(TextRole::Label, tokens.text, label);
    Some(surfaced!(button, tokens.control).child(label))
}
