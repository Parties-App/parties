//! One report of the page [`party_reports`](super::party_reports): what was
//! reported and by whom, and what can be done about it. Beside the lists, or,
//! in a narrow window, over them in two halves.

use lurq::{
    components::{Button, Column, Rect, Row, ScrollVertical, Spacer, Stack, Text},
    layout::{Alignment, layout_kind::Justify},
    node::{Element, padding::Padding},
};

use super::{
    avatar::{AvatarLook, avatar},
    control::{Grouped, INERT, Named, Off, Role, Said},
    icon::{Icon, icon},
    icon_button,
    party_settings::{plain_button, primary_button},
    profile_card::action,
    surface::{FILL, glass, scrollbar, surfaced},
};
use crate::{
    commands::{AdminCommand, Command, ReportCommand},
    model::{KeptMessage, MessageNow, OpenedReport, ReportOutcome, SettledReport},
    msg,
    theme::{
        TextRole, Tokens,
        tokens::RADIUS_CHIP,
        typography::{fixed, paragraph, text},
    },
    view_model::ShellModel,
};

/// The panel beside the lists.
const WIDTH: f32 = 340.0;
const PADDING: f32 = 20.0;
/// The half that says what to do, in a narrow window, and the space before
/// it.
const DEEDS: f32 = 260.0;
const HALVES_GAP: f32 = 24.0;
/// Between the parts of a report.
const GAP: f32 = 14.0;
const HEAD: f32 = 28.0;
const AVATAR: f32 = 40.0;
/// The names of the facts.
const FACT_NAME: f32 = 84.0;
/// Above this the text of the message scrolls in its block.
const TEXT_MOST: f32 = 220.0;
const BUTTON_GAP: f32 = 8.0;
/// The space around what is in the block of the message, and how much of it
/// at the right the scrollbar of a long text has for itself.
const BLOCK_PADDING: f32 = 12.0;
const BAR: f32 = 8.0;

/// The report that is opened.
pub(super) fn panel(tokens: &Tokens, model: &ShellModel, report: &OpenedReport) -> Stack {
    let close = icon_button(
        tokens,
        Icon::Close,
        14.0,
        tokens.text_secondary,
        (HEAD, HEAD),
        RADIUS_CHIP,
        tokens.row_hover.fill,
    )
    .id("report-close")
    .on_click(model.command(Command::Reports(ReportCommand::Show(None))))
    .named(msg::common_close());
    let head = Row::new()
        .width(FILL)
        .height(HEAD)
        .align_items(Alignment::Center)
        .child(text(TextRole::HeadingPage, tokens.text, msg::report_one()))
        .child(Spacer::new().flex(1.0))
        .child(close);
    let content = Column::new()
        .width(FILL)
        .padding(PADDING)
        .spacing(GAP)
        .child(head);
    let (reported, deeds) = (reported(tokens, report), deeds(tokens, model, report));
    let content = if tokens.fit.narrow {
        content.child(
            Row::new()
                .width(FILL)
                .spacing(HALVES_GAP)
                .child(reported.flex(1.0))
                .child(deeds.width(DEEDS)),
        )
    } else {
        content.child(reported.width(FILL)).child(deeds.width(FILL))
    };
    glass(&tokens.panel_reading, content)
        .id("report-panel")
        .width(WIDTH)
}

/// Who and what was reported, by whom, when and why.
fn reported(tokens: &Tokens, report: &OpenedReport) -> Column {
    let person = Row::new()
        .width(FILL)
        .spacing(12.0)
        .align_items(Alignment::Center)
        .child(avatar(tokens, &report.avatar, AvatarLook::plain(AVATAR)))
        .child(
            Column::new()
                .flex(1.0)
                .spacing(1.0)
                .child(
                    paragraph(TextRole::BodyStrong, tokens.text, &report.name)
                        .id("report-name")
                        .width(FILL),
                )
                .child(
                    paragraph(TextRole::Caption, tokens.text_muted, &report.standing)
                        .id("report-standing")
                        .width(FILL),
                ),
        );
    let facts = [
        (
            "reason",
            msg::report_fact_reason(),
            Some(report.reason.label()),
        ),
        ("by", msg::report_fact_by(), Some(report.reporter.as_str())),
        ("when", msg::report_fact_when(), Some(report.when.as_str())),
        (
            "channel",
            msg::report_fact_channel(),
            report.channel.as_deref(),
        ),
    ];
    let mut list = Column::new().width(FILL).spacing(BUTTON_GAP);
    for (id, name, value) in facts {
        if let Some(value) = value {
            list = list.child(fact(tokens, id, name, value));
        }
    }
    let mut column = Column::new().spacing(GAP).child(person).child(list);
    if !report.note.is_empty() {
        let name = text(
            TextRole::Caption,
            tokens.text_muted,
            msg::report_fact_note(),
        );
        let words = paragraph(TextRole::Detail, tokens.text, &report.note).width(FILL);
        column = column.child(
            Column::new()
                .id("report-note-text")
                .width(FILL)
                .spacing(4.0)
                .child(name)
                .child(words),
        );
    }
    match &report.message {
        Some(message) => column.child(kept_message(tokens, message)),
        None => column,
    }
}

fn fact(tokens: &Tokens, id: &str, name: &str, value: &str) -> Row {
    Row::new()
        .id(format!("report-fact-{id}"))
        .width(FILL)
        .spacing(BUTTON_GAP)
        .child(paragraph(TextRole::Caption, tokens.text_muted, name).width(FACT_NAME))
        .child(paragraph(TextRole::Detail, tokens.text, value).flex(1.0))
}

/// The copy of the message that the report keeps.
fn kept_message(tokens: &Tokens, message: &KeptMessage) -> Column {
    let mut block = surfaced!(
        Column::new()
            .id("report-message")
            .width(FILL)
            .padding_custom(Padding::all(BLOCK_PADDING).right(BLOCK_PADDING - BAR))
            .spacing(BUTTON_GAP),
        tokens.block
    )
    .child(beside_the_bar(paragraph(
        TextRole::Caption,
        tokens.text_muted,
        msg::report_message_then(),
    )));
    if !message.text.is_empty() {
        let words =
            paragraph(TextRole::Detail, tokens.text, &message.text).id("report-message-text");
        block = block.child(
            ScrollVertical::new(beside_the_bar(words))
                .id("report-message-scroll")
                .scrollbar(scrollbar(tokens))
                .width(FILL)
                .max_height(TEXT_MOST),
        );
    }
    for file in &message.files {
        block = block.child(
            Row::new()
                .class("report-file")
                .width(FILL)
                .padding_custom(Padding::new().right(BAR))
                .spacing(6.0)
                .align_items(Alignment::Center)
                .child(icon(Icon::File, 14.0, tokens.text_muted))
                .child(paragraph(TextRole::Caption, tokens.text_secondary, file).flex(1.0)),
        );
    }
    block
}

/// A text of the block, clear of where the scrollbar goes.
fn beside_the_bar(words: Text) -> Row {
    Row::new()
        .width(FILL)
        .padding_custom(Padding::new().right(BAR))
        .child(words.flex(1.0))
}

/// What can be done: about the message, about the person, and about the
/// report itself.
fn deeds(tokens: &Tokens, model: &ShellModel, report: &OpenedReport) -> Column {
    let of_the_message = report
        .message
        .as_ref()
        .and_then(|message| about_message(tokens, model, report, message));
    // What is done about the message stands right under it. A line parts the
    // rest from what is over it, which in the narrow card is nothing.
    let has_line_over_first = !tokens.fit.narrow && of_the_message.is_none();
    let parts: Vec<Element> = [
        of_the_message,
        moderation(tokens, model, report),
        Some(match &report.settled {
            Some(settled) => settled_strip(tokens, settled).into(),
            None => settling(tokens, model, report).into(),
        }),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut column = Column::new().spacing(GAP);
    for (at, part) in parts.into_iter().enumerate() {
        if (at > 0 || has_line_over_first) && report.settled.is_none() {
            let line = Rect::new(FILL, 1.0).background(tokens.hairline);
            column = column.child(line.id(format!("report-line-{at}")));
        }
        column = column.child(part);
    }
    column
}

/// `button` as it is while the party is told of the outcome: off.
fn pressable(
    model: &ShellModel,
    report: &OpenedReport,
    button: Button,
    command: Command,
) -> Button {
    if report.settling {
        button.opacity(INERT).off()
    } else {
        button.on_click(model.command(command))
    }
}

/// Going to the message and deleting it, or that it is gone.
fn about_message(
    tokens: &Tokens,
    model: &ShellModel,
    report: &OpenedReport,
    message: &KeptMessage,
) -> Option<Element> {
    if message.now == MessageNow::Deleted {
        return Some(
            Row::new()
                .id("report-message-deleted")
                .width(FILL)
                .spacing(BUTTON_GAP)
                .child(icon(Icon::Trash, 16.0, tokens.text_muted))
                .child(
                    paragraph(
                        TextRole::Detail,
                        tokens.text_muted,
                        msg::report_message_deleted(),
                    )
                    .flex(1.0),
                )
                .into(),
        );
    }
    let go = report.actions.go_to_message.then(|| {
        let button = action(tokens, "report-go", Icon::Chat, msg::report_go(), false);
        let command = ReportCommand::GoToMessage(report.id);
        pressable(model, report, button, Command::Reports(command))
    });
    let delete = report.actions.delete_message.then(|| {
        let words = msg::message_menu_delete();
        let button = action(tokens, "report-delete", Icon::Trash, words, true);
        let command = ReportCommand::AskDeleteMessage(report.id);
        pressable(model, report, button, Command::Reports(command))
    });
    let share = if tokens.fit.narrow {
        Share::Stacked
    } else {
        Share::InLine(0.0)
    };
    buttons(share, [go, delete])
}

fn moderation(tokens: &Tokens, model: &ShellModel, report: &OpenedReport) -> Option<Element> {
    let user = report.user;
    let kick = report.actions.kick.then(|| {
        let button = action(tokens, "report-kick", Icon::Kick, msg::member_kick(), true);
        let command = Command::Admin(AdminCommand::KickMember(user));
        pressable(model, report, button, command)
    });
    let ban = report.actions.ban.then(|| {
        let button = action(tokens, "report-ban", Icon::Ban, msg::member_ban(), true);
        let command = Command::Admin(AdminCommand::BanMember(user));
        pressable(model, report, button, command)
    });
    let line = buttons(halves(tokens), [kick, ban])?;
    let title = fixed(
        TextRole::Caption,
        tokens.text_muted,
        msg::member_moderation(),
    );
    Some(
        Column::new()
            .width(FILL)
            .spacing(BUTTON_GAP)
            .child(title)
            .child(line)
            .into(),
    )
}

/// How two buttons share the width.
enum Share {
    /// One under the other.
    Stacked,
    /// In a line, each at least this wide and as wide as its words want, and
    /// its part of the rest; one under the other where the words of a
    /// language are longer.
    InLine(f32),
}

/// Two halves of the column the buttons are in, while the words of both fit.
fn halves(tokens: &Tokens) -> Share {
    let column = if tokens.fit.narrow {
        DEEDS
    } else {
        WIDTH - PADDING * 2.0
    };
    Share::InLine((column - BUTTON_GAP) / 2.0)
}

/// The buttons that are there.
fn buttons(share: Share, buttons: [Option<Button>; 2]) -> Option<Element> {
    let buttons: Vec<Button> = buttons.into_iter().flatten().collect();
    if buttons.is_empty() {
        return None;
    }
    let row = Row::new().width(FILL).spacing(BUTTON_GAP).arrows();
    Some(match share {
        Share::Stacked => Column::new()
            .width(FILL)
            .spacing(BUTTON_GAP)
            .arrows()
            .with_children(buttons.into_iter().map(|button| button.width(FILL)))
            .into(),
        Share::InLine(least) => row
            .wrap()
            .with_children(
                buttons
                    .into_iter()
                    .map(|button| button.min_width(least).flex_full(1.0, 1.0, None)),
            )
            .into(),
    })
}

/// The two outcomes. Neither can be taken back, and neither tells anybody
/// but the administrators.
fn settling(tokens: &Tokens, model: &ShellModel, report: &OpenedReport) -> Column {
    let id = report.id;
    let settle = |button: Button, outcome| {
        let command = Command::Reports(ReportCommand::Settle {
            report: id,
            outcome,
        });
        let button = button.justify(Justify::Center);
        pressable(model, report, button, command)
    };
    let (dismissed, dealt_with) = (ReportOutcome::Dismissed, ReportOutcome::DealtWith);
    let plain = plain_button(tokens, "report-dismiss", dismissed.label());
    let primary = primary_button(tokens, "report-deal-with", None, dealt_with.label());
    let outcomes = buttons(
        halves(tokens),
        [
            Some(settle(plain, dismissed)),
            Some(settle(primary, dealt_with)),
        ],
    );
    let hint = paragraph(TextRole::Caption, tokens.text_muted, &report.settle_hint());
    Column::new()
        .width(FILL)
        .spacing(10.0)
        .child(hint.id("report-settle-hint").width(FILL))
        .with_children(outcomes)
}

/// What became of the report.
fn settled_strip(tokens: &Tokens, settled: &SettledReport) -> Row {
    surfaced!(
        Row::new()
            .id("report-settled")
            .role(Role::Status)
            .width(FILL)
            .padding_vertical(10.0)
            .padding_horizontal(12.0)
            .spacing(10.0)
            .align_items(Alignment::Center),
        tokens.block_lit
    )
    .child(icon(Icon::CheckCircle, 16.0, tokens.accent))
    .child(
        Column::new()
            .flex(1.0)
            .spacing(1.0)
            .child(text(
                TextRole::LabelStrong,
                tokens.text,
                settled.outcome.label(),
            ))
            .child(
                paragraph(TextRole::Caption, tokens.text_muted, &settled.by)
                    .id("report-settled-by")
                    .width(FILL),
            ),
    )
}
