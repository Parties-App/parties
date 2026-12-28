//! Headless tests of the dialog that reports a message or a person.

mod common;

use std::sync::Arc;

use common::Harness;
use lurq::{
    app::{
        ClipboardReader,
        events::{ClipboardContent, ScrollPhase},
    },
    layout::quad::QuadContent,
};
use parties_proto::limits::MAX_REPORT_NOTE_CHARS;
use parties_ui::{
    fixtures::{self, Pictures},
    model::{Prompt, ReportDialog, ReportReason, ShellState, ToastKind},
    theme::Tokens,
};

fn state(about_message: bool, change: impl FnOnce(&mut ReportDialog)) -> ShellState {
    let mut state = fixtures::glass_report_dialog(&Pictures::none(), about_message);
    if let Some(Prompt::Report(dialog)) = &mut state.prompt {
        change(dialog);
    }
    state
}

fn dialog(shell: &Harness) -> ReportDialog {
    match shell.model.snapshot().prompt {
        Some(Prompt::Report(dialog)) => dialog,
        other => panic!("the dialog was expected, not {other:?}"),
    }
}

/// Types `words` where the caret is.
fn types(shell: &mut Harness, words: &str) {
    for letter in words.chars() {
        shell.key(&letter.to_string());
    }
}

struct Copied(String);

impl ClipboardReader for Copied {
    fn read_text(&self) -> Option<String> {
        Some(self.0.clone())
    }

    fn read(&self) -> Option<ClipboardContent> {
        Some(ClipboardContent::text(self.0.clone()))
    }
}

/// Presses "Send report" and tells whether that sent it.
fn sends(shell: &mut Harness) -> bool {
    shell.click("prompt-accept");
    !shell.exists("prompt")
}

#[test]
fn it_opens_without_a_reason_and_cannot_be_sent() {
    let mut shell = Harness::with(state(true, |_| {}));
    assert_eq!(shell.text("prompt-title"), "Report this message");
    assert!(shell.exists("report-about"));
    assert!(
        shell
            .text("report-excerpt")
            .starts_with("You play like a bot.")
    );
    assert_eq!(
        shell.text("report-who-sees"),
        "The administrators of Night Shift see this report with your name. Maks is not told."
    );
    assert_eq!(shell.text("report-note-count"), "0 of 500");
    assert!(!shell.exists("report-refused"));
    assert_eq!(shell.focused().as_deref(), Some("report-reason-spam"));
    assert!(shell.has_class("prompt-accept", "inert"));
    assert!(!sends(&mut shell));
    assert_eq!(dialog(&shell).reason, None);
}

#[test]
fn a_reason_is_enough_and_the_note_goes_with_it() {
    let mut shell = Harness::with(state(false, |_| {}));
    assert_eq!(shell.text("prompt-title"), "Report Maks");
    assert!(!shell.exists("report-about"), "a person has no excerpt");
    shell.click("report-reason-insults");
    assert_eq!(dialog(&shell).reason, Some(ReportReason::Insults));
    assert!(!shell.has_class("prompt-accept", "inert"));
    assert!(sends(&mut shell));
    let toasts = shell.model.snapshot().toasts;
    let sent = toasts.last().expect("a notice");
    assert_eq!(
        (sent.text.as_str(), &sent.kind),
        ("Report sent.", &ToastKind::Done)
    );
}

#[test]
fn the_keyboard_takes_a_reason_writes_a_note_and_goes_out() {
    let mut shell = Harness::with(state(true, |_| {}));
    shell.key("ArrowDown");
    shell.key("ArrowDown");
    assert_eq!(shell.focused().as_deref(), Some("report-reason-explicit"));
    assert_eq!(dialog(&shell).reason, Some(ReportReason::Explicit));
    shell.key("ArrowUp");
    assert_eq!(shell.focused().as_deref(), Some("report-reason-insults"));
    assert_eq!(dialog(&shell).reason, Some(ReportReason::Insults));

    // The set is one stop of Tab; then the note and the two buttons.
    shell.key("Tab");
    assert_eq!(shell.focused().as_deref(), Some("report-note-input"));
    types(&mut shell, "Twice");
    shell.key("Enter");
    types(&mut shell, "today");
    assert_eq!(shell.model.prompt_name_signal().get(), "Twice\ntoday");
    assert_eq!(shell.text("report-note-count"), "11 of 500");
    assert!(shell.exists("prompt"), "Enter in the note is a new line");
    shell.key("Tab");
    assert_eq!(shell.focused().as_deref(), Some("prompt-cancel"));
    shell.key("Tab");
    assert_eq!(shell.focused().as_deref(), Some("prompt-accept"));

    shell.key("Escape");
    assert!(!shell.exists("prompt"), "without a question");
}

#[test]
fn a_full_note_takes_no_more() {
    let mut shell = Harness::with(state(true, |_| {}));
    let full = "x".repeat(MAX_REPORT_NOTE_CHARS);
    shell.model.prompt_name_signal().set(full.clone());
    shell.pass();
    shell.click("report-note-input");
    types(&mut shell, "y");
    assert_eq!(shell.model.prompt_name_signal().get(), full);
    assert_eq!(shell.text("report-note-count"), "500 of 500");

    // Of a text that is too long, what there is room for.
    shell.model.prompt_name_signal().set(String::new());
    shell.pass();
    let copied = Copied("z".repeat(MAX_REPORT_NOTE_CHARS + 30));
    shell.tree.set_clipboard_reader(Some(Arc::new(copied)));
    let apple = cfg!(target_os = "macos");
    let (key, code) = ("v".to_owned(), "KeyV".to_owned());
    shell
        .tree
        .key_down_with_meta(key, code, false, !apple, false, apple);
    shell.pass();
    let taken = shell.model.prompt_name_signal().get();
    assert_eq!(taken.chars().count(), MAX_REPORT_NOTE_CHARS);
}

#[test]
fn everything_is_off_while_it_is_on_its_way() {
    let on_its_way = state(true, |dialog| {
        dialog.reason = Some(ReportReason::Insults);
        dialog.note = "Twice today".to_owned();
        dialog.sending = true;
    });
    let mut shell = Harness::with(on_its_way);
    for button in ["prompt-accept", "prompt-cancel"] {
        assert!(shell.has_class(button, "inert"), "{button}");
        shell.click(button);
        assert!(dialog(&shell).sending, "{button}");
    }
    shell.click("report-reason-spam");
    assert_eq!(dialog(&shell).reason, Some(ReportReason::Insults));
    shell.click("report-note-input");
    types(&mut shell, "!");
    assert_eq!(shell.model.prompt_name_signal().get(), "Twice today");
    // Nor does Escape or a press beside it close it.
    shell.key("Escape");
    shell.click_at((60.0, 700.0));
    assert!(shell.exists("prompt"));
}

#[test]
fn a_refusal_stands_over_the_buttons_and_takes_nothing_away() {
    let refused = |gone| {
        state(true, |dialog| {
            dialog.reason = Some(ReportReason::Spam);
            dialog.note = "Twice today".to_owned();
            dialog.refused = Some("There are too many reports right now.".to_owned());
            dialog.gone = gone;
        })
    };
    let mut shell = Harness::with(refused(false));
    let line = shell.bounds("report-refused");
    let who = shell.bounds("report-who-sees");
    let send = shell.bounds("prompt-accept");
    assert!(who.1 + who.3 < line.1 && line.1 + line.3 < send.1);
    assert_eq!(shell.model.prompt_name_signal().get(), "Twice today");
    shell.click("report-reason-other");
    assert_eq!(dialog(&shell).reason, Some(ReportReason::Other));
    assert!(sends(&mut shell));

    // What is gone cannot be reported again.
    let mut shell = Harness::with(refused(true));
    assert!(!sends(&mut shell));
}

#[test]
fn without_a_connection_it_waits_with_what_was_written() {
    let lost = state(true, |dialog| {
        dialog.reason = Some(ReportReason::Spam);
        dialog.note = "Twice today".to_owned();
        dialog.connected = false;
    });
    let mut shell = Harness::with(lost);
    assert!(!sends(&mut shell));
    assert_eq!(dialog(&shell).note, "Twice today");
}

#[test]
fn the_owner_of_the_party_is_said_to_see_it_too() {
    let mut shell = Harness::with(state(false, |dialog| dialog.about_owner = true));
    assert!(
        shell
            .text("report-who-sees")
            .ends_with("Maks owns this party and can see it too.")
    );
}

/// The dialog in the lowest window there is.
fn in_the_lowest_window(change: impl FnOnce(&mut ReportDialog)) -> Harness {
    let mut shell = Harness::with(state(true, change));
    shell.tree.resize(1020, 640);
    shell.pass();
    shell
}

#[test]
fn it_fits_the_lowest_window() {
    let mut shell = in_the_lowest_window(|_| {});
    let (_, top, width, height) = shell.bounds("prompt");
    assert_eq!(width, 440.0);
    // Under the title bar, and with the margins of a dialog.
    assert!(top >= 68.0 && top + height <= 624.0, "{top} {height}");
    let (_, send, _, high) = shell.bounds("prompt-accept");
    assert_eq!(send + high + 24.0, top + height, "all of it is there");
}

#[test]
fn a_refusal_and_long_names_scroll_in_the_lowest_window() {
    let refused = |dialog: &mut ReportDialog| {
        dialog.reason = Some(ReportReason::Spam);
        dialog.refused = Some("There are too many reports right now. Try again later.".to_owned());
    };
    let long = |dialog: &mut ReportDialog| {
        refused(dialog);
        dialog.name = "Maximilian of the northern lighthouse".to_owned();
        dialog.party = "The night shift of everybody who cannot sleep before a match".to_owned();
        dialog.about_owner = true;
    };
    // Letters wider than the height is reckoned with, and no refusal.
    let wide = |dialog: &mut ReportDialog| {
        dialog.reason = Some(ReportReason::Spam);
        dialog.name = "W".repeat(20);
        dialog.party = "W".repeat(25);
    };
    for change in [&refused as &dyn Fn(&mut ReportDialog), &long, &wide] {
        let mut shell = in_the_lowest_window(|dialog| change(dialog));
        let (left, top, _, height) = shell.bounds("prompt");
        let end = top + height;
        assert!(top >= 68.0 && end <= 624.0, "{top} {height}");
        let bottom = |shell: &mut Harness| {
            let (_, y, _, high) = shell.bounds("prompt-accept");
            y + high
        };
        assert!(
            bottom(&mut shell) + 24.0 > end,
            "it is higher than the room"
        );
        // The wheel brings the end of it, with its space under it.
        let at = (left + 220.0, top + 40.0);
        shell
            .tree
            .scroll(at.0, at.1, 0.0, -400.0, ScrollPhase::Scroll);
        shell.pass();
        assert_eq!(bottom(&mut shell) + 24.0, end);
        assert!(sends(&mut shell));
    }
}

/// As every dialog, a little above the middle of the window.
#[test]
fn it_stands_where_the_dialogs_stand() {
    for change in [
        (|_| {}) as fn(&mut ReportDialog),
        |dialog| dialog.excerpt = "Short".to_owned(),
        |dialog| dialog.refused = Some("There are too many reports right now.".to_owned()),
    ] {
        let mut shell = Harness::with(state(true, change));
        let (_, top, _, height) = shell.bounds("prompt");
        let middle = top + height / 2.0 + 20.0;
        assert!((middle - 450.0).abs() <= 1.0, "{top} {height}");
    }
}

/// Where the caret stands, from its upper to its lower end.
fn caret(shell: &Harness) -> (f32, f32) {
    let accent = Tokens::for_light(shell.model.light()).accent;
    let quads = shell.tree.painted_quads();
    let caret = quads.iter().find(|quad| {
        let is_lit = matches!(quad.content, QuadContent::Rect { color, .. } if color == accent);
        is_lit && quad.width <= 3.0 && quad.height > 10.0
    });
    let caret = caret.expect("the caret is painted");
    (caret.y, caret.y + caret.height)
}

/// Also in a line that no Enter began, in the lowest window and at the size
/// of the design.
#[test]
fn the_line_that_is_written_is_always_in_view() {
    for size in [(1020, 640), (1440, 900)] {
        let mut shell = Harness::with(state(true, |_| {}));
        shell.tree.resize(size.0, size.1);
        shell.pass();
        let (field, dialog) = (shell.bounds("report-note"), shell.bounds("prompt"));
        assert_eq!(field.3, 72.0, "as it is drawn");
        shell.click("report-note-input");
        let written = "the same song again and again until long after midnight";
        for word in written.split_inclusive(' ').cycle().take(30) {
            types(&mut shell, word);
            let (from, to) = caret(&shell);
            let is_inside = from >= field.1 && to <= field.1 + field.3;
            assert!(is_inside, "{size:?}: {from}..{to} in {field:?}");
        }
        shell.key("Enter");
        let (from, to) = caret(&shell);
        assert!(from >= field.1 && to <= field.1 + field.3, "{size:?}");
        // Nothing grew with the text.
        let now = (shell.bounds("report-note"), shell.bounds("prompt"));
        assert_eq!(now, (field, dialog), "{size:?}");
    }
}
