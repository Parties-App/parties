//! The dialog that tells the administrators of a party about a message or a
//! person: why, a few words if there is something to add, and who will read
//! it.

use lurq::{
    app::events::{KeyboardEvent, TextInputEvent},
    components::{Button, Column, Row, Spacer, Stack},
    layout::{Alignment, layout_kind::Justify},
};

use super::{
    avatar::{AvatarLook, avatar},
    control::{Grouped, INERT, Off, Role, Said, Waits, control},
    icon::{Icon, icon},
    party_settings::{BUTTON, plain_button, primary_button},
    prompts,
    settings_voice::radio_mark,
    surface::{FILL, surfaced},
};
use crate::{
    commands::{Command, ReportCommand},
    model::{ReportDialog, ReportReason, count_of_note, fitting_note},
    msg,
    theme::{
        Animated, TextRole, Tokens,
        tokens::RADIUS_CHIP,
        typography::{paragraph, text, text_area},
    },
    view_model::ShellModel,
};

/// The message, in its block: the author's picture, or the name and two
/// lines, and the space around them.
const ABOUT_PADDING: (f32, f32) = (10.0, 12.0);
const AVATAR: f32 = 32.0;
const ABOUT_LINES: u32 = 2;
const ABOUT_GAP: f32 = 10.0;
/// A line of small text, which every heading of the dialog is, and the name
/// over the message.
const LINE: f32 = 16.0;
const NAME: f32 = 17.0;
/// About how wide a letter of the small text and of the sentences is.
const SMALL_LETTER: f32 = 6.3;
const SENTENCE_LETTER: f32 = 6.7;
/// The width of what is in the dialog.
const CONTENT: f32 = prompts::WIDTH - prompts::PADDING * 2.0;
const REASON: f32 = 36.0;
const REASONS: f32 = REASON * ReportReason::ALL.len() as f32;
/// How far a reason under the pointer reaches past the texts around it.
const REASON_REACH: f32 = 8.0;
const NOTE: f32 = 72.0;
/// A line of the sentences under the field.
const SENTENCE: f32 = 17.0;
/// What nothing can be changed of while the report is on its way.
const DEAF: f32 = 0.45;

/// About how many lines `words` take.
fn lines(words: &str, width: f32, letter: f32) -> f32 {
    (words.chars().count() as f32 * letter / width)
        .ceil()
        .max(1.0)
}

/// About what the dialog takes under its title, by which it is placed.
pub(super) fn height(report: &ReportDialog) -> f32 {
    let about = if report.excerpt.is_empty() {
        0.0
    } else {
        let words = CONTENT - ABOUT_PADDING.1 * 2.0 - AVATAR - ABOUT_GAP;
        let quoted = lines(&report.excerpt, words, SMALL_LETTER).min(ABOUT_LINES as f32);
        14.0 + ABOUT_PADDING.0 * 2.0 + (NAME + LINE * quoted).max(AVATAR)
    };
    let reasons = 14.0 + LINE + 4.0 + REASONS;
    let note = 10.0 + LINE + 6.0 + NOTE;
    let sentences = |words: &str| SENTENCE * lines(words, CONTENT, SENTENCE_LETTER);
    let who_sees = 14.0 + sentences(&report.who_sees());
    let refused = match &report.refused {
        Some(refused) => 12.0 + sentences(refused),
        None => 0.0,
    };
    about + reasons + note + who_sees + refused + 20.0 + BUTTON
}

/// Puts what the dialog asks under the title that is in `column`.
pub(super) fn content(
    tokens: &Tokens,
    model: &ShellModel,
    column: Column,
    report: &ReportDialog,
) -> Column {
    let mut column = column;
    if !report.excerpt.is_empty() {
        column = column
            .child(Spacer::new().height(14.0))
            .child(about(tokens, report));
    }
    let mut asks = Column::new()
        .width(FILL)
        .overflow_visible()
        .child(Spacer::new().height(14.0))
        .child(text(
            TextRole::Control,
            tokens.text_secondary,
            report.question(),
        ))
        .child(Spacer::new().height(4.0))
        .child(reasons(tokens, model, report))
        .child(Spacer::new().height(10.0))
        .child(note(tokens, model, report))
        .follows_state();
    if report.sending {
        asks = asks.opacity(DEAF).inert(true).class("dim");
    }
    column = column.child(asks).child(Spacer::new().height(14.0)).child(
        paragraph(TextRole::Detail, tokens.text_secondary, &report.who_sees())
            .id("report-who-sees")
            .width(FILL),
    );
    if let Some(refused) = &report.refused {
        column = column.child(Spacer::new().height(12.0)).child(
            Row::new()
                .id("report-refused")
                .role(Role::Alert)
                .width(FILL)
                .spacing(8.0)
                .child(icon(Icon::Warning, 16.0, tokens.danger_icon))
                .child(paragraph(TextRole::Detail, tokens.danger_label, refused).flex(1.0)),
        );
    }
    column
        .child(Spacer::new().height(20.0))
        .child(ways_out(tokens, model, report))
}

/// The message as the administrators will read it.
fn about(tokens: &Tokens, report: &ReportDialog) -> Row {
    surfaced!(
        Row::new()
            .id("report-about")
            .width(FILL)
            .padding_vertical(ABOUT_PADDING.0)
            .padding_horizontal(ABOUT_PADDING.1)
            .spacing(ABOUT_GAP),
        tokens.block
    )
    .child(avatar(tokens, &report.avatar, AvatarLook::plain(AVATAR)))
    .child(
        Column::new()
            .flex(1.0)
            .child(text(TextRole::LabelStrong, tokens.text, &report.name))
            .child(
                paragraph(TextRole::Caption, tokens.text_muted, &report.excerpt)
                    .id("report-excerpt")
                    .max_lines(ABOUT_LINES)
                    .width(FILL),
            ),
    )
}

fn reasons(tokens: &Tokens, model: &ShellModel, report: &ReportDialog) -> Stack {
    let mut list = Column::new().arrows();
    for (at, reason) in ReportReason::ALL.into_iter().enumerate() {
        list = list.child(reason_row(tokens, model, at, report.reason == Some(reason)));
    }
    let (reaching, height) = (CONTENT + REASON_REACH * 2.0, REASONS);
    Stack::new()
        .width(FILL)
        .height(height)
        .overflow_visible()
        .child(list.absolute(-REASON_REACH, 0.0, reaching, height))
}

/// The reason that is `at` in the list. An arrow goes to the one beside it,
/// as in every group, and takes it as well.
fn reason_row(tokens: &Tokens, model: &ShellModel, at: usize, current: bool) -> Button {
    let reason = ReportReason::ALL[at];
    let take = |reason| Command::Reports(ReportCommand::SetReason(reason));
    let hover = tokens.row_hover.fill;
    let by_key = model.clone();
    control(tokens)
        .radio(current)
        .id(format!("report-reason-{}", reason.slug()))
        .width(FILL)
        .height(REASON)
        .padding_horizontal(REASON_REACH)
        .spacing(10.0)
        .align_items(Alignment::Center)
        .rounded(RADIUS_CHIP)
        .hover_fill(hover)
        .on_click(model.command(take(reason)))
        .on_key_down(move |event: KeyboardEvent| {
            if !event.focus_within {
                return;
            }
            let to = match event.key.as_str() {
                "ArrowDown" => at.checked_add(1),
                "ArrowUp" => at.checked_sub(1),
                _ => None,
            };
            if let Some(reason) = to.and_then(|to| ReportReason::ALL.get(to)) {
                by_key.dispatch(take(*reason));
            }
        })
        .child(radio_mark(tokens, current))
        .child(text(TextRole::Body, tokens.text, reason.label()))
}

/// The field for a few words, and how much of it is used.
fn note(tokens: &Tokens, model: &ShellModel, report: &ReportDialog) -> Column {
    let written = model.prompt_name_signal();
    let head = Row::new()
        .width(FILL)
        .justify(Justify::SpaceBetween)
        .child(text(
            TextRole::Control,
            tokens.text_secondary,
            msg::report_note(),
        ))
        .child(
            text(
                TextRole::Caption,
                tokens.text_muted,
                &count_of_note(&written.get()),
            )
            .id("report-note-count"),
        );
    let field = surfaced!(
        Row::new()
            .id("report-note")
            .width(FILL)
            .height(NOTE)
            .padding_vertical(9.0)
            .padding_horizontal(12.0),
        tokens.field
    )
    .child(
        text_area(TextRole::Body, tokens.text, tokens.text_muted, written)
            .id("report-note-input")
            .called(msg::report_note())
            .placeholder(msg::report_note_hint())
            .caret_color(tokens.accent)
            .selection_color(tokens.accent_line)
            .disabled(report.sending)
            .on_input(holds_a_note)
            .flex(1.0)
            .height(FILL),
    );
    Column::new()
        .width(FILL)
        .child(head)
        .child(Spacer::new().height(6.0))
        .child(field)
}

/// A note takes no more than a report holds. What is typed into a full one
/// is not taken; of a longer text that is put in, as much as there is room
/// for.
pub(crate) fn holds_a_note(event: TextInputEvent) {
    let Some(fitting) = fitting_note(&event.new_value) else {
        return;
    };
    event.prevent_default();
    let before = event.value.get_untracked();
    // Only an addition at the end: anything else would push out words that
    // are there.
    if fitting.len() > before.len() && fitting.starts_with(&before) {
        event.value.set(fitting);
    }
}

fn ways_out(tokens: &Tokens, model: &ShellModel, report: &ReportDialog) -> Row {
    let cancel = plain_button(tokens, "prompt-cancel", msg::common_cancel());
    let cancel = if report.sending {
        cancel.opacity(INERT).off()
    } else {
        cancel.on_click(model.command(Command::CancelPrompt))
    };
    let send = primary_button(tokens, "prompt-accept", None, msg::report_send());
    let send = if report.can_send() {
        send.on_click(model.command(Command::AcceptPrompt))
    } else if report.sending {
        // It keeps the keyboard: the party may refuse the report.
        send.opacity(INERT).waits()
    } else {
        send.opacity(INERT).off()
    };
    Row::new()
        .width(FILL)
        .height(BUTTON)
        .spacing(8.0)
        .justify(Justify::End)
        .child(cancel)
        .child(send)
}
