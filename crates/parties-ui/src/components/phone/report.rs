//! One report over the list of them: who and what was reported, by whom and
//! why, and under it what can be done about the message, the person and the
//! report itself.

use std::sync::{Mutex, PoisonError};

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::{Button, Column, Row},
    layout::Alignment,
    node::{Element, color::Color},
};

use super::{
    buttons::{able, growing_button},
    frame::{Frame, GAP, ICON, MARGIN},
    navigation::Navigation,
    panel::{panel, panels, scrolls},
    setting_rows::{SETTING, rows_panel, takes_away},
    sheet_parts::SPACE,
};
use crate::{
    commands::{AdminCommand, Command, ReportCommand},
    components::{
        avatar::{AvatarLook, avatar},
        control::{Role, Said},
        icon::{Icon, icon},
        surface::{FILL, surfaced},
        tokens,
    },
    model::{KeptMessage, MessageNow, OpenedReport, ReportOutcome, SettledReport},
    msg,
    theme::{
        Surface, TextRole, Tokens,
        tokens::RADIUS_PANEL,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

const PICTURE: f32 = 48.0;
/// Between the parts of the first panel, and between two facts.
const BETWEEN: f32 = 14.0;
/// The names of the facts.
const FACT_NAME: f32 = 88.0;
/// The space around what is in the block of the message, over and beside it.
const BLOCK: (f32, f32) = (12.0, 14.0);
/// Between the line over the outcomes and their buttons.
const OUTCOMES: f32 = 10.0;

/// The page. It goes on to show a report while it leaves.
#[derive(Default)]
pub(super) struct ReportPage {
    last: Mutex<Option<OpenedReport>>,
}

impl Component for ReportPage {
    type Props = Navigation;

    fn create(_ctx: &mut Ctx) -> Self {
        Self::default()
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let frame = Frame::of(ctx);
        let navigation = ctx.props::<Navigation>().clone();
        let model = navigation.model();
        let report = {
            let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(now) = model.report_shown() {
                *last = Some(now);
            }
            last.clone()
        };
        let page = report.map_or_else(panels, |report| shown(&tokens, &frame, model, &report));
        scrolls(&tokens, &frame, page)
    }
}

fn shown(tokens: &Tokens, frame: &Frame, model: &ShellModel, report: &OpenedReport) -> Column {
    let page = panels().child(panel(tokens, reported(tokens, frame, model, report)));
    if let Some(settled) = &report.settled {
        return page.child(settled_strip(tokens, settled));
    }
    let deeds = deeds(tokens, model, report);
    let page = if deeds.is_empty() {
        page
    } else {
        page.child(rows_panel(tokens, deeds).id("phone-report-deeds"))
    };
    page.child(panel(tokens, settling(tokens, model, report)))
}

/// `button` with what it does, off while the party is told of the outcome.
fn pressable(
    model: &ShellModel,
    report: &OpenedReport,
    button: Button,
    command: Command,
) -> Button {
    able(button, !report.settling, model.command(command))
}

/// Who and what was reported, by whom, when and why.
fn reported(tokens: &Tokens, frame: &Frame, model: &ShellModel, report: &OpenedReport) -> Column {
    let words = Column::new()
        .flex(1.0)
        .spacing(2.0)
        .child(
            paragraph(TextRole::Heading, tokens.text, &report.name)
                .id("phone-report-name")
                .width(FILL),
        )
        .child(
            paragraph(TextRole::Caption, tokens.text_muted, &report.standing)
                .id("phone-report-standing")
                .width(FILL),
        );
    let person = Row::new()
        .width(FILL)
        .spacing(MARGIN)
        .align_items(Alignment::Center)
        .child(avatar(tokens, &report.avatar, AvatarLook::plain(PICTURE)))
        .child(words);
    let column = Column::new()
        .width(FILL)
        .padding(SPACE)
        .spacing(BETWEEN)
        .child(person)
        .child(facts(tokens, frame, report));
    match &report.message {
        Some(message) => column
            .child(kept_message(tokens, message))
            .with_children(way_to_message(tokens, model, report, message)),
        None => column,
    }
}

fn facts(tokens: &Tokens, frame: &Frame, report: &OpenedReport) -> Column {
    let note = Some(report.note.as_str()).filter(|note| !note.is_empty());
    let facts = [
        (
            "reason",
            msg::report_fact_reason(),
            Some(report.reason.label()),
        ),
        ("by", msg::report_fact_by(), Some(&*report.reporter)),
        ("when", msg::report_fact_when(), Some(&*report.when)),
        (
            "channel",
            msg::report_fact_channel(),
            report.channel.as_deref(),
        ),
        ("note", msg::report_fact_note(), note),
    ];
    let mut list = Column::new().width(FILL).spacing(GAP);
    for (id, name, value) in facts {
        if let Some(value) = value {
            let name = paragraph(TextRole::Detail, tokens.text_muted, name)
                .id(format!("phone-report-fact-{id}-name"));
            let value = paragraph(TextRole::Detail, tokens.text, value);
            let id = format!("phone-report-fact-{id}");
            list = if frame.has_large_texts() {
                let fact = Column::new().id(id).width(FILL);
                list.child(fact.child(name.width(FILL)).child(value.width(FILL)))
            } else {
                let fact = Row::new().id(id).width(FILL).spacing(GAP);
                list.child(fact.child(name.width(FACT_NAME)).child(value.flex(1.0)))
            };
        }
    }
    list
}

/// The copy of the message that the report keeps, whole: the page scrolls.
fn kept_message(tokens: &Tokens, message: &KeptMessage) -> Column {
    let then = paragraph(
        TextRole::Caption,
        tokens.text_muted,
        msg::report_message_then(),
    );
    let mut block = surfaced!(
        Column::new()
            .id("phone-report-message")
            .width(FILL)
            .padding_vertical(BLOCK.0)
            .padding_horizontal(BLOCK.1)
            .spacing(GAP),
        tokens.block
    )
    .child(then.width(FILL));
    if !message.text.is_empty() {
        block = block.child(
            paragraph(TextRole::Body, tokens.text_body, &message.text)
                .id("phone-report-message-text")
                .width(FILL),
        );
    }
    for file in &message.files {
        block = block.child(
            Row::new()
                .class("phone-report-file")
                .width(FILL)
                .spacing(GAP)
                .align_items(Alignment::Center)
                .child(icon(Icon::File, SPACE, tokens.text_muted))
                .child(paragraph(TextRole::Detail, tokens.text_secondary, file).flex(1.0)),
        );
    }
    block
}

/// The way to the message itself, or that it is gone.
fn way_to_message(
    tokens: &Tokens,
    model: &ShellModel,
    report: &OpenedReport,
    message: &KeptMessage,
) -> Option<Element> {
    if message.now == MessageNow::Deleted {
        let words = msg::report_message_deleted();
        let words = paragraph(TextRole::Detail, tokens.text_secondary, words);
        return Some(
            Row::new()
                .id("phone-report-message-deleted")
                .width(FILL)
                .spacing(GAP)
                .align_items(Alignment::Center)
                .child(icon(Icon::Trash, ICON, tokens.text_muted))
                .child(words.flex(1.0))
                .into(),
        );
    }
    report.actions.go_to_message.then(|| {
        let plain = (tokens.control, tokens.text);
        let button = growing_button(tokens, plain, Some(Icon::Chat), msg::report_go());
        let command = Command::Reports(ReportCommand::GoToMessage(report.id));
        pressable(model, report, button.id("phone-report-go"), command).into()
    })
}

/// What can be done to the message and to the person. Each asks first.
fn deeds(tokens: &Tokens, model: &ShellModel, report: &OpenedReport) -> Vec<Element> {
    let (actions, user) = (&report.actions, report.user);
    let delete = ReportCommand::AskDeleteMessage(report.id);
    let deeds = [
        (
            actions.delete_message,
            (Icon::Trash, msg::message_menu_delete()),
            "phone-report-delete",
            Command::Reports(delete),
        ),
        (
            actions.kick,
            (Icon::Kick, msg::member_kick()),
            "phone-report-kick",
            Command::Admin(AdminCommand::KickMember(user)),
        ),
        (
            actions.ban,
            (Icon::Ban, msg::member_ban()),
            "phone-report-ban",
            Command::Admin(AdminCommand::BanMember(user)),
        ),
    ];
    let allowed = deeds.into_iter().filter(|(allowed, ..)| *allowed);
    allowed
        .map(|(_, look, id, command)| {
            let row = takes_away(tokens, look, SETTING).id(id);
            pressable(model, report, row, command).into()
        })
        .collect()
}

/// The two outcomes. Neither can be taken back, and neither tells anybody
/// but the administrators.
fn settling(tokens: &Tokens, model: &ShellModel, report: &OpenedReport) -> Column {
    let button = |look: (Surface, Color), outcome: ReportOutcome, id: &str| {
        let button = growing_button(tokens, look, None, outcome.label()).id(id);
        let settle = ReportCommand::Settle {
            report: report.id,
            outcome,
        };
        pressable(model, report, button, Command::Reports(settle))
    };
    let accent = (tokens.send, tokens.on_accent);
    let plain = (tokens.control, tokens.text);
    let hint = paragraph(
        TextRole::Detail,
        tokens.text_secondary,
        &report.settle_hint(),
    );
    Column::new()
        .width(FILL)
        .padding(SPACE)
        .spacing(OUTCOMES)
        .child(hint.id("phone-report-settle-hint").width(FILL))
        .child(button(
            accent,
            ReportOutcome::DealtWith,
            "phone-report-deal-with",
        ))
        .child(button(
            plain,
            ReportOutcome::Dismissed,
            "phone-report-dismiss",
        ))
}

/// What became of the report, in place of all that could be done.
fn settled_strip(tokens: &Tokens, settled: &SettledReport) -> Row {
    let words = Column::new()
        .flex(1.0)
        .spacing(2.0)
        .child(text(
            TextRole::LabelStrong,
            tokens.text,
            settled.outcome.label(),
        ))
        .child(
            paragraph(TextRole::Caption, tokens.text_muted, &settled.by)
                .id("phone-report-settled-by")
                .width(FILL),
        );
    let strip = Row::new()
        .id("phone-report-settled")
        .role(Role::Status)
        .width(FILL)
        .padding_vertical(MARGIN)
        .padding_horizontal(SPACE)
        .spacing(MARGIN)
        .align_items(Alignment::Center);
    let lit = Surface {
        radius: RADIUS_PANEL,
        ..tokens.block_lit
    };
    surfaced!(strip, lit)
        .child(icon(Icon::Check, ICON, tokens.accent))
        .child(words)
}
