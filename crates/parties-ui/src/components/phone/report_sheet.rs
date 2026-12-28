//! The sheet that tells the administrators of a party about a message or a
//! person: why, a few words if there is something to add, and who will read
//! it.

use lurq::{
    components::{Button, Column, Row, Text},
    core::ElementRef,
    layout::{Alignment, layout_kind::Justify},
    node::{Element, color::Color},
};

use super::{
    buttons::{able, goes_on, growing_button},
    frame::{Frame, ICON, MARGIN},
    join_code::Targets,
    navigation::Navigation,
    setting_rows::grows,
    sheet_parts::{SPACE, group, rule, sheet},
};
use crate::{
    commands::{Command, ReportCommand},
    components::{
        avatar::{AvatarLook, avatar},
        control::{Grouped, Role, Said},
        icon::{Icon, icon},
        note_field::note_field,
        surface::{FILL, surfaced},
    },
    model::{ReportDialog, ReportReason, count_of_note},
    msg,
    theme::{
        Surface, TextRole, Tokens,
        tokens::RADIUS_BLOCK,
        typography::{EXCERPT_CLASS, paragraph, text},
    },
    view_model::ShellModel,
};

/// Between the parts of the sheet, and between its two buttons.
const BETWEEN: f32 = 14.0;
const BUTTONS: f32 = 10.0;
const AVATAR: f32 = 40.0;
/// How much of a long name and of the message is shown.
const ABOUT_LINES: u32 = 2;
/// The least height of a reason.
const REASON: f32 = 48.0;
/// The field for the note, the whole lines there are in it, and the space
/// around its text. Where the texts are large it is made of whole lines, so
/// many of so high.
const NOTE: f32 = 72.0;
const NOTE_LINES: u16 = 2;
const NOTE_PADDING: (f32, f32) = (9.0, 12.0);
const LARGE_NOTE: (u16, f32) = (3, 22.0);
/// What nothing can be changed of while the report is on its way.
const REASONS_OFF: f32 = 0.4;
const NOTE_OFF: f32 = 0.45;

/// The sheet of `report`. Its field and its way to send are of `targets`.
pub(super) fn report_sheet(
    tokens: &Tokens,
    frame: &Frame,
    navigation: &Navigation,
    report: &ReportDialog,
    targets: &Targets,
) -> Column {
    let model = navigation.model();
    let line = |role: TextRole, color: Color, words: &str| -> Text {
        paragraph(role, color, words).width(FILL)
    };
    let title = line(TextRole::HeadingLarge, tokens.text, &report.title());
    let mut content = sheet(frame)
        .id("phone-report-sheet")
        .spacing(BETWEEN)
        .child(title.id("phone-sheet-title"));
    if !report.excerpt.is_empty() {
        content = content.child(about(tokens, report));
    }
    let reasons = reasons(tokens, model, report);
    let written = written(tokens, frame, model, report, &targets.note);
    let (reasons, written) = if report.sending {
        (
            reasons.class("dim").opacity(REASONS_OFF).inert(true),
            written.class("dim").opacity(NOTE_OFF).inert(true),
        )
    } else {
        (reasons, written)
    };
    let who_sees = line(TextRole::Detail, tokens.text_secondary, &report.who_sees());
    content = content
        .child(reasons)
        .child(written)
        .child(who_sees.id("phone-report-who-sees"));
    if let Some(refused) = &report.refused {
        content = content.child(
            Row::new()
                .id("phone-report-refused")
                .role(Role::Alert)
                .width(FILL)
                .spacing(BUTTONS)
                .child(icon(Icon::Warning, ICON, tokens.danger_icon))
                .child(paragraph(TextRole::Detail, tokens.danger_label, refused).flex(1.0)),
        );
    }
    content.child(ways_out(tokens, navigation, report, &targets.send))
}

/// The message as the administrators will read it.
fn about(tokens: &Tokens, report: &ReportDialog) -> Row {
    let words = Column::new()
        .flex(1.0)
        .spacing(2.0)
        .child(
            paragraph(TextRole::CaptionStrong, tokens.text, &report.name)
                .id("phone-report-about-name")
                .class(EXCERPT_CLASS)
                .max_lines(ABOUT_LINES)
                .width(FILL),
        )
        .child(
            paragraph(TextRole::Caption, tokens.text_muted, &report.excerpt)
                .id("phone-report-excerpt")
                .class(EXCERPT_CLASS)
                .max_lines(ABOUT_LINES)
                .width(FILL),
        );
    Row::new()
        .id("phone-report-about")
        .width(FILL)
        .spacing(MARGIN)
        .align_items(Alignment::Center)
        .child(avatar(tokens, &report.avatar, AvatarLook::plain(AVATAR)))
        .child(words)
}

/// Why: one of them is taken. No line says so over them; who cannot see that
/// they belong together is told what they answer.
fn reasons(tokens: &Tokens, model: &ShellModel, report: &ReportDialog) -> Column {
    let mut list = group(tokens)
        .id("phone-report-reasons")
        .called(report.question())
        .arrows();
    for (index, reason) in ReportReason::ALL.into_iter().enumerate() {
        if index > 0 {
            list = list.child(rule(tokens));
        }
        list = list.child(reason_row(
            tokens,
            model,
            reason,
            report.reason == Some(reason),
        ));
    }
    list
}

/// It grows with its text, which takes a second line where it is large. The
/// keyboard stays when it is taken: without it the sheet would go down, and
/// the next tap would land on something else.
fn reason_row(tokens: &Tokens, model: &ShellModel, reason: ReportReason, taken: bool) -> Button {
    let take = ReportCommand::SetReason(reason);
    let row = grows(tokens, REASON)
        .radio(taken)
        .id(format!("phone-report-reason-{}", reason.slug()))
        .padding_horizontal(SPACE)
        .rounded(RADIUS_BLOCK)
        .on_click(goes_on(model, Command::Reports(take)))
        .child(paragraph(TextRole::Label, tokens.text, reason.label()).flex(1.0));
    if taken {
        row.child(icon(Icon::Check, ICON, tokens.accent))
    } else {
        row
    }
}

/// The field for a few words, and how much of it is used.
fn written(
    tokens: &Tokens,
    frame: &Frame,
    model: &ShellModel,
    report: &ReportDialog,
    note: &ElementRef,
) -> Column {
    let words = model.prompt_name_signal();
    let count = count_of_note(&words.get());
    let name = text(TextRole::Control, tokens.text_secondary, msg::report_note());
    let count = text(TextRole::Caption, tokens.text_muted, &count).id("phone-report-note-count");
    let head: Element = if frame.has_large_texts() {
        Column::new().width(FILL).child(name).child(count).into()
    } else {
        Row::new()
            .width(FILL)
            .spacing(BUTTONS)
            .align_items(Alignment::Center)
            .justify(Justify::SpaceBetween)
            .child(name)
            .child(count)
            .into()
    };
    let border = if note.focus_signal().get() {
        tokens.accent
    } else {
        tokens.field.border
    };
    let (height, lines) = if frame.has_large_texts() {
        let (lines, line) = LARGE_NOTE;
        let height = f32::from(lines) * line * frame.grown + 2.0 * NOTE_PADDING.0;
        (height, lines)
    } else {
        (NOTE * frame.grown, NOTE_LINES)
    };
    let place = surfaced!(
        Row::new().id("phone-report-note").width(FILL),
        Surface {
            border,
            ..tokens.field
        }
    );
    // A finger finds the field anywhere in its box.
    let input = note_field(tokens, words, height, lines)
        .id("phone-report-note-input")
        .ref_element(note.clone())
        .disabled(report.sending)
        .padding_vertical(NOTE_PADDING.0)
        .padding_horizontal(NOTE_PADDING.1);
    Column::new()
        .width(FILL)
        .spacing(6.0)
        .child(head)
        .child(place.child(input))
}

/// Sending it and giving it up. Neither can be pressed while it is on its
/// way.
fn ways_out(
    tokens: &Tokens,
    navigation: &Navigation,
    report: &ReportDialog,
    send_button: &ElementRef,
) -> Column {
    let (accent, plain) = (
        (tokens.send, tokens.on_accent),
        (tokens.control, tokens.text),
    );
    let send = growing_button(tokens, accent, None, msg::report_send())
        .id("phone-report-send")
        .ref_element(send_button.clone());
    let cancel = growing_button(tokens, plain, None, msg::common_cancel());
    let cancel = cancel.id("phone-report-cancel");
    let sends = navigation.on_press(|navigation| {
        // The answer is under it: a notice, or why the party refused.
        navigation.put_keyboard_away();
        navigation.model().dispatch(Command::AcceptPrompt);
    });
    let gives_up = navigation.model().command(Command::CancelPrompt);
    Column::new()
        .width(FILL)
        .spacing(BUTTONS)
        .child(able(send, report.can_send(), sends))
        .child(able(cancel, !report.sending, gives_up))
}
