//! The lines of what runs in a voice channel, first under its row.

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::{Button, Column, Placement, Stack},
    core::ElementRef,
    layout::{Alignment, layout_kind::Justify},
    node::{Element, padding::Padding},
};

use super::super::{
    Arrivals,
    channel_list::{MENU_PADDING, MENU_ROW, menu_row},
    control::{Grouped, HasMenu, Role, Said, control, hangs, still, stop},
    icon::{Icon, icon},
    menu_below,
    party_plugins::sign,
    surface::{FILL, glass, surfaced},
    tokens,
};
use crate::{
    commands::{ActivityCommand, Command},
    model::{ActivityLine, ActivityRef, RoomId},
    msg,
    theme::{
        Animated, Enter, Exit, TextRole, Tokens, color::over, motion::ListRow, tokens::RADIUS_CHIP,
        typography::text,
    },
    view_model::ShellModel,
};

/// The picture of the plugin in its line.
const SIGN: f32 = 16.0;
/// Width of the menu of a line.
const MENU_WIDTH: f32 = 244.0;

/// The lines of one voice channel. They follow what runs there themselves: the
/// list around them is not drawn anew for it.
pub(in crate::components) struct RoomActivities {
    /// The line whose menu is open.
    anchor: ElementRef,
    /// Which lines came while the list was on show.
    arrivals: Arrivals<RoomId, u64>,
}

#[derive(Clone, PartialEq)]
pub(in crate::components) struct RoomActivitiesProps {
    pub model: ShellModel,
    pub room: RoomId,
    /// The user is in the channel.
    pub lit: bool,
}

impl Component for RoomActivities {
    type Props = RoomActivitiesProps;

    fn create(_ctx: &mut Ctx) -> Self {
        Self {
            anchor: ElementRef::new(),
            arrivals: Arrivals::new(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let RoomActivitiesProps { model, room, lit } = ctx.props::<RoomActivitiesProps>().clone();
        let mut column = Column::new()
            .id(format!("room-{}-activities", room.0))
            .width(FILL)
            .keeps_leaving();
        let running = model.activities_in(room);
        let opened_with = self.arrivals.opened_with(room, || {
            let lines = running.iter().flat_map(|running| &running.lines);
            lines.map(|line| line.activity.id).collect()
        });
        let Some(running) = running else {
            return column;
        };
        // As the rows of the people under them.
        let place = if lit {
            ListRow::RoomMember
        } else {
            ListRow::RoomMemberApart
        };
        let open = model.activity_line_menu();
        let mut menu_of = None;
        for line in &running.lines {
            let mut row = activity_line(&tokens, &model, line, (&running.name, lit));
            if open == Some(line.activity) {
                row = row.ref_element(self.anchor.clone());
                menu_of = open;
            }
            let id = line.activity.id;
            if !opened_with.contains(&id) {
                row = row.entering(tokens.motion, Enter::Row);
            }
            column = column.child(
                Column::new()
                    .key(format!("activity-{id}"))
                    .width(FILL)
                    .height(place.slot_height())
                    .justify(Justify::End)
                    .clip()
                    .leaving(tokens.motion, Exit::Row(place))
                    .child(row),
            );
        }
        column.with_children(menu_of.map(|activity| {
            hangs(
                ctx,
                &model,
                self.anchor.clone(),
                model.activity_line_menu_signal(),
                menu_below(&tokens, line_menu(&tokens, &model, activity)),
            )
            .placement(Placement::BottomStart)
            .offset(0.0, 4.0)
        }))
    }
}

/// The line of an activity in the channel `channel`. A press opens its page. The
/// keyboard stops here where there is something to do: to open it, or to end it.
fn activity_line(
    tokens: &Tokens,
    model: &ShellModel,
    line: &ActivityLine,
    (channel, lit): (&str, bool),
) -> Button {
    let (icon_color, color) = if lit {
        (tokens.accent, tokens.accent_text)
    } else {
        (tokens.text_muted, tokens.text_secondary)
    };
    let picture: Element = match &line.picture {
        Some(picture) => sign(tokens, Some(picture), SIGN),
        None => icon(Icon::Puzzle, SIGN, icon_color).into(),
    };
    let mut row = match line.can_open {
        true => control(tokens)
            .on_click(model.command(Command::Activities(ActivityCommand::Open(line.activity)))),
        false if line.can_end => stop(tokens),
        false => still(),
    };
    if line.can_open || line.can_end {
        row = row.hover_fill(tokens.row_hover.fill);
    }
    if line.can_end {
        let menu = ActivityCommand::OpenLineMenu(line.activity);
        row = row.has_menu(model, Command::Activities(menu));
    }
    let name = if line.is_open {
        let under_pointer = over(tokens.row_hover.fill, tokens.control_lit.fill);
        row = surfaced!(row, tokens.control_lit).hover_tint(under_pointer);
        msg::activities_line_open(&line.text, channel)
    } else {
        msg::activities_line(&line.text, channel)
    };
    if !line.can_open {
        row = row.role(Role::Group);
    }
    row.id(format!("activity-{}", line.activity.id))
        .class("activity-line")
        .called(&name)
        .width(FILL)
        .height(ListRow::RoomMember.slot_height())
        .padding_custom(Padding::new().right(10.0).left(32.0))
        .spacing(8.0)
        .align_items(Alignment::Center)
        .rounded(RADIUS_CHIP)
        .child(picture)
        .child(text(TextRole::Control, color, &line.text).flex(1.0))
}

fn line_menu(tokens: &Tokens, model: &ShellModel, activity: ActivityRef) -> Stack {
    let end = Command::Activities(ActivityCommand::End(activity));
    let label = ("activity-end", Icon::Close, msg::activities_end());
    let rows = Column::new()
        .width(FILL)
        .padding(MENU_PADDING)
        .menu_arrows()
        .child(menu_row(tokens, model, label, end, true));
    // A popup is measured without a height limit, so the glass needs its
    // height spelled out.
    glass(&tokens.menu, rows)
        .id("activity-line-menu")
        .width(MENU_WIDTH)
        .height(MENU_PADDING * 2.0 + MENU_ROW)
}
