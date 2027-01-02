//! The bar over the page of an activity: what it is, who started it, and the two
//! ways out, for the user alone and for everybody.

use lurq::{
    app::{ctx::Ctx, events::MouseEvent},
    components::{Button, Column, Placement, Row, Stack},
    core::ElementRef,
    layout::Alignment,
    node::{Element, padding::Padding},
};

use super::super::{
    channel_list::{MENU_PADDING, MENU_ROW, menu_row},
    control::{Grouped, Named, Said, control, hangs},
    icon::{Icon, icon},
    icon_button, menu_below,
    party_plugins::sign,
    surface::{FILL, glass},
};
use crate::{
    commands::{ActivityCommand, Command},
    model::{ActivityPage, PageStands, WholeScreen},
    msg,
    theme::{
        Animated, TextRole, Tokens,
        tokens::RADIUS_CONTROL,
        typography::{fixed, text},
    },
    view_model::{ShellModel, set_if_changed},
};

pub(super) const BAR: f32 = 44.0;
/// From this width on the bar says everything; below, a menu does.
const WIDE: f32 = 640.0;
const SIGN: f32 = 18.0;
/// Side of a button that has no word.
const ACTION: f32 = 32.0;
const MENU_WIDTH: f32 = 244.0;
/// The line in the menu that says who started the activity.
const MENU_LINE: f32 = 28.0;

pub(super) fn bar(
    ctx: &Ctx,
    tokens: &Tokens,
    model: &ShellModel,
    (page, width): (&ActivityPage, f32),
    (more, fill): (&ElementRef, &ElementRef),
) -> Row {
    let sign: Element = match &page.picture {
        Some(picture) => sign(tokens, Some(picture), SIGN),
        None => icon(Icon::Puzzle, SIGN, tokens.accent).into(),
    };
    let started_by = msg::activities_started_by(&page.started_by);
    let is_wide = width >= WIDE;
    let mut words = Row::new()
        .flex(1.0)
        .spacing(10.0)
        .align_items(Alignment::Center)
        .child(text(TextRole::LabelStrong, tokens.text, &page.name).id("activity-page-name"));
    if is_wide {
        let who = text(TextRole::Caption, tokens.text_muted, &started_by);
        words = words.child(who.id("activity-page-who"));
    }
    let bar = Row::new()
        .id("activity-page-bar")
        .width(FILL)
        .height(BAR)
        .padding_custom(Padding::new().left(14.0).right(6.0))
        .spacing(10.0)
        .align_items(Alignment::Center)
        .child(sign)
        .child(words)
        .with_children(screen_button(tokens, model, page, fill));
    let bar = if is_wide {
        // The window grew while it was open.
        set_if_changed(&model.page_menu_signal(), false);
        bar.with_children(page.can_end.then(|| end_button(tokens, model, page)))
    } else {
        bar.child(more_menu(ctx, tokens, model, (page, &started_by), more))
    };
    let close = ActivityCommand::Close(page.number);
    bar.child(
        icon_button(
            tokens,
            Icon::Close,
            16.0,
            tokens.text_secondary,
            (ACTION, ACTION),
            RADIUS_CONTROL,
            tokens.row_hover.fill,
        )
        .id("activity-page-close")
        .on_click(model.command(Command::Activities(close)))
        .named_among(
            &msg::activities_page_close(&page.name),
            "close",
            Placement::Top,
        ),
    )
}

/// "Whole screen", and the way back from there. A page that is over has nothing to show
/// there.
fn screen_button(
    tokens: &Tokens,
    model: &ShellModel,
    page: &ActivityPage,
    fill: &ElementRef,
) -> Option<Element> {
    if matches!(page.stands, PageStands::Over(_)) {
        return None;
    }
    let (glyph, words, to) = if page.full_screen {
        let words = msg::activities_page_leave_screen();
        (Icon::FullscreenExit, words, None)
    } else {
        let words = msg::activities_page_whole_screen();
        let to = WholeScreen::Page(page.number);
        (Icon::Fullscreen, words, Some(to))
    };
    let button = icon_button(
        tokens,
        glyph,
        18.0,
        tokens.text_secondary,
        (ACTION, ACTION),
        RADIUS_CONTROL,
        tokens.row_hover.fill,
    );
    let button = button
        .id("activity-page-screen")
        .ref_element(fill.clone())
        .on_click(model.command_once(Command::SetFullscreen(to)));
    Some(button.named_among(words, "screen", Placement::Top))
}

fn end_button(tokens: &Tokens, model: &ShellModel, page: &ActivityPage) -> Button {
    let end = ActivityCommand::End(page.activity);
    control(tokens)
        .id("activity-page-end")
        .height(ACTION)
        .padding_horizontal(10.0)
        .align_items(Alignment::Center)
        .rounded(RADIUS_CONTROL)
        .hover_fill(tokens.row_hover.fill)
        .on_click(model.command(Command::Activities(end)))
        .child(fixed(
            TextRole::Label,
            tokens.danger_label,
            msg::activities_end(),
        ))
}

/// The three dots, with what the narrow bar leaves out. A press on them while
/// the menu is open closes it, as the toolkit does.
fn more_menu(
    ctx: &Ctx,
    tokens: &Tokens,
    model: &ShellModel,
    (page, started_by): (&ActivityPage, &str),
    more: &ElementRef,
) -> Stack {
    let (open, pressed, number) = (model.page_menu_signal(), model.clone(), page.number);
    let is_open = open.get();
    let button = icon_button(
        tokens,
        Icon::More,
        18.0,
        tokens.text_secondary,
        (ACTION, ACTION),
        RADIUS_CONTROL,
        tokens.row_hover.fill,
    )
    .id("activity-page-more")
    .ref_element(more.clone())
    .expanded(is_open)
    .on_click(move |event: MouseEvent| {
        pressed.pressed(&event);
        let open = pressed.page_menu_signal();
        if open.get_untracked() {
            open.set(false);
        } else {
            let menu = ActivityCommand::OpenPageMenu(number);
            pressed.dispatch(Command::Activities(menu));
        }
    })
    .named_among(msg::activities_page_more(), "more", Placement::Top);
    let menu = is_open.then(|| {
        let who = Row::new()
            .width(FILL)
            .height(MENU_LINE)
            .padding_horizontal(10.0)
            .align_items(Alignment::Center)
            .child(text(TextRole::Caption, tokens.text_muted, started_by));
        let end = page.can_end.then(|| {
            let end = Command::Activities(ActivityCommand::End(page.activity));
            let label = ("activity-page-end", Icon::Close, msg::activities_end());
            menu_row(tokens, model, label, end, true)
        });
        let rows = MENU_LINE + if end.is_some() { MENU_ROW } else { 0.0 };
        let content = Column::new()
            .width(FILL)
            .padding(MENU_PADDING)
            .menu_arrows()
            .child(who)
            .with_children(end);
        // A popup is measured without a height limit, so the glass needs its
        // height spelled out.
        let menu = glass(&tokens.menu, content)
            .id("activity-page-menu")
            .width(MENU_WIDTH)
            .height(MENU_PADDING * 2.0 + rows);
        hangs(ctx, model, more.clone(), open, menu_below(tokens, menu))
            .placement(Placement::BottomEnd)
            .offset(0.0, 4.0)
    });
    Stack::new().child(button).with_children(menu)
}
