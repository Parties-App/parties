//! The sheet that reports a message or a person.

mod common;

use common::{
    close,
    looks::{SIZES, has_icon, ink, look, restless, safe_area, texts},
    phone::{KEYBOARD, Phone, SAFE, SIZE},
    phone_reports::twice_as_large,
    room::lose,
};
use lurq::{app::window::SafeAreaInsets, layout::quad::QuadContent};
use parties_proto::limits::MAX_REPORT_NOTE_CHARS;
use parties_ui::{
    Command,
    commands::ReportCommand,
    components::icon::Icon,
    fixtures::{self, Pictures},
    model::{Prompt, ReportDialog, ReportReason, ShellState},
    theme::Tokens,
};

const SHEET: &str = "phone-report-sheet";
const SEND: &str = "phone-report-send";
const CANCEL: &str = "phone-report-cancel";
const NOTE: &str = "phone-report-note-input";
const INSULTS: &str = "phone-report-reason-insults";
/// The smallest phone.
const SMALL: (u32, u32) = (320, 568);

fn state(about_message: bool, change: impl FnOnce(&mut ReportDialog)) -> ShellState {
    let mut state = fixtures::glass_report_dialog(&Pictures::none(), about_message);
    if let Some(Prompt::Report(dialog)) = &mut state.prompt {
        change(dialog);
    }
    state
}

fn at_size(size: (u32, u32), change: impl FnOnce(&mut ReportDialog)) -> Phone {
    let mut phone = Phone::sized(state(true, change), size, safe_area(size));
    assert!(phone.exists(SHEET));
    phone.sent();
    phone
}

fn sheet(change: impl FnOnce(&mut ReportDialog)) -> Phone {
    at_size(SIZE, change)
}

fn dialog(phone: &Phone) -> ReportDialog {
    match phone.window.model.prompt() {
        Some(Prompt::Report(dialog)) => dialog,
        other => panic!("the sheet was expected, not {other:?}"),
    }
}

fn edit(phone: &mut Phone, change: impl FnOnce(&mut ReportDialog)) {
    phone.change(|state| match &mut state.prompt {
        Some(Prompt::Report(dialog)) => change(dialog),
        other => panic!("the sheet was expected, not {other:?}"),
    });
}

fn note(phone: &Phone) -> String {
    phone.window.model.prompt_name_signal().get()
}

fn types(phone: &mut Phone, words: &str) {
    for letter in words.chars() {
        phone.window.key(&letter.to_string());
    }
    phone.settle();
}

/// Whether `id` is in the part of the sheet over what the system covers, `end`
/// from the top of the window. The sheet itself goes on under its lower edge.
fn is_in_view(phone: &mut Phone, id: &str, end: f32) -> bool {
    let top = phone.in_sheet("sheet").1;
    let (_, y, _, height) = phone.in_sheet(id);
    y >= top && y + height <= end
}

/// The end of a window of `size` that is covered as `safe` says.
fn end((_, height): (u32, u32), safe: SafeAreaInsets) -> f32 {
    height as f32 - safe.bottom
}

/// What is painted of the texts of the sheet that lost their end, but for the
/// excerpt. `cut` looks for a text where it is laid out, and a sheet is
/// painted elsewhere.
fn cut_in_sheet(phone: &Phone) -> Vec<String> {
    let sheet = texts(phone, SHEET);
    let is_cut = |text: &str| {
        let start = text.strip_suffix('\u{2026}').map(str::trim_end);
        start.is_some_and(|start| {
            let mut whole = sheet.iter().filter(|whole| whole.starts_with(start));
            whole.any(|whole| whole != text && !whole.starts_with("You play"))
        })
    };
    let quads = phone.window.tree.painted_quads();
    let painted = quads.into_iter().filter_map(|quad| match quad.content {
        QuadContent::Text { text, .. } => Some(text.to_string()),
        _ => None,
    });
    painted.filter(|text| is_cut(text)).collect()
}

/// Scrolls the sheet to its end.
fn to_the_end(phone: &mut Phone) {
    let (x, y, width, _) = phone.in_sheet("sheet");
    phone.scroll((x + width / 2.0, y + 60.0), 3000.0);
}

#[test]
fn it_opens_without_a_reason_and_cannot_be_sent() {
    let mut phone = sheet(|_| {});
    assert_eq!(
        phone.window.text("phone-sheet-title"),
        "Report this message"
    );
    let about = texts(&phone, "phone-report-about");
    // The first is the letter in place of a picture.
    assert_eq!(about[1], "Maks");
    assert!(about[2].starts_with("You play like a bot."));
    assert_eq!(
        texts(&phone, "phone-report-reasons"),
        [
            "Spam",
            "Insults or threats",
            "Sexual or violent content",
            "Something else"
        ]
    );
    assert_eq!(
        phone.window.text("phone-report-who-sees"),
        "The administrators of Night Shift see this report with your name. Maks is not told."
    );
    assert_eq!(phone.window.text("phone-report-note-count"), "0 of 500");
    assert!(!phone.exists("phone-report-refused"));
    assert!(phone.window.has_class(SEND, "dim"));
    phone.tap_in_sheet(SEND);
    assert_eq!(phone.sent(), []);
    assert_eq!(dialog(&phone).reason, None);
}

#[test]
fn a_person_has_no_excerpt() {
    let mut phone = Phone::new(state(false, |_| {}));
    assert_eq!(phone.window.text("phone-sheet-title"), "Report Maks");
    assert!(!phone.exists("phone-report-about"));
}

#[test]
fn a_reason_is_enough_and_a_notice_says_that_it_was_sent() {
    let mut phone = sheet(|_| {});
    let accent = Tokens::for_light(phone.window.model.light()).accent;
    assert!(!has_icon(&mut phone, INSULTS, Icon::Check, accent));
    phone.tap_in_sheet(INSULTS);
    let take = ReportCommand::SetReason(ReportReason::Insults);
    assert_eq!(phone.sent(), [Command::Reports(take)]);
    assert!(has_icon(&mut phone, INSULTS, Icon::Check, accent));
    phone.tap_in_sheet("phone-report-reason-spam");
    assert!(!has_icon(&mut phone, INSULTS, Icon::Check, accent));
    phone.sent();
    assert!(!phone.window.has_class(SEND, "dim"));
    phone.tap_in_sheet(SEND);
    assert_eq!(phone.sent(), [Command::AcceptPrompt]);
    assert!(!phone.exists("sheet"));
    let toasts = phone.window.model.snapshot().toasts;
    assert_eq!(toasts.last().expect("a notice").text, "Report sent.");
}

#[test]
fn it_is_given_up_without_a_question() {
    let ways: [fn(&mut Phone); 4] = [
        |phone| phone.tap_in_sheet(CANCEL),
        |phone| assert!(phone.back()),
        |phone| phone.tap((195.0, 60.0)),
        |phone| {
            let (x, y, width, _) = phone.in_sheet("sheet");
            let x = x + width / 2.0;
            phone.swipe((x, y + 10.0), (x, y + 500.0));
        },
    ];
    for gives_up in ways {
        let mut phone = sheet(|dialog| dialog.reason = Some(ReportReason::Spam));
        gives_up(&mut phone);
        assert_eq!(phone.sent(), [Command::CancelPrompt]);
        assert!(!phone.exists("sheet"));
    }
}

#[test]
fn the_note_has_lines_a_count_and_an_end() {
    let mut phone = sheet(|_| {});
    // The whole box is the field.
    let (x, y, width, height) = phone.in_sheet("phone-report-note");
    assert_eq!(height, 72.0);
    phone.tap((x + width - 6.0, y + height - 6.0));
    assert_eq!(phone.window.focused().as_deref(), Some(NOTE));
    types(&mut phone, "Twice");
    phone.window.key("Enter");
    types(&mut phone, "today");
    assert_eq!(note(&phone), "Twice\ntoday");
    assert_eq!(phone.window.text("phone-report-note-count"), "11 of 500");
    assert!(phone.exists(SHEET), "Enter in the note is a new line");

    let full = "x".repeat(MAX_REPORT_NOTE_CHARS);
    phone.window.model.prompt_name_signal().set(full.clone());
    phone.settle();
    types(&mut phone, "y");
    assert_eq!(note(&phone), full);
    assert_eq!(phone.window.text("phone-report-note-count"), "500 of 500");
}

/// The keyboard of the device lifts the sheet: the field stays in view with
/// "Send report", which on the smallest phone a finger scrolls to.
#[test]
fn the_keyboard_covers_neither_the_field_nor_the_way_to_send() {
    let low = SafeAreaInsets {
        bottom: 260.0,
        keyboard: 226.0,
        ..KEYBOARD
    };
    for (size, up) in [(SIZE, KEYBOARD), ((360, 640), low), (SMALL, low)] {
        let mut phone = at_size(size, |dialog| dialog.reason = Some(ReportReason::Spam));
        if !is_in_view(&mut phone, NOTE, end(size, SAFE)) {
            to_the_end(&mut phone);
        }
        phone.tap_in_sheet(NOTE);
        phone.safe_area(up);
        assert!(is_in_view(&mut phone, NOTE, end(size, up)), "{size:?}");
        let sends = is_in_view(&mut phone, SEND, end(size, up));
        assert!(sends || size == SMALL, "{size:?}");
        types(&mut phone, "Twice");
        assert_eq!(note(&phone), "Twice", "{size:?}");

        to_the_end(&mut phone);
        assert!(is_in_view(&mut phone, SEND, end(size, up)), "{size:?}");
        phone.sent();
        phone.tap_in_sheet(SEND);
        assert_eq!(phone.sent(), [Command::AcceptPrompt], "{size:?}");
    }
}

/// Nothing moves under a finger that takes a reason and goes on to send.
#[test]
fn a_reason_leaves_the_keyboard_and_the_sheet_where_they_are() {
    let mut phone = sheet(|_| {});
    phone.tap_in_sheet(NOTE);
    phone.safe_area(KEYBOARD);
    let (place, end) = (phone.in_sheet(SEND), end(SIZE, KEYBOARD));
    // The last reasons are over the field.
    let reason = "phone-report-reason-other";
    assert!(is_in_view(&mut phone, reason, end));
    phone.tap_in_sheet(reason);
    assert_eq!(dialog(&phone).reason, Some(ReportReason::Other));
    assert_eq!(phone.window.focused().as_deref(), Some(NOTE));
    assert_eq!(phone.in_sheet(SEND), place);
}

#[test]
fn back_and_a_tap_beside_the_field_put_the_keyboard_away_first() {
    for by_back in [false, true] {
        let mut phone = sheet(|_| {});
        phone.tap_in_sheet(NOTE);
        phone.safe_area(KEYBOARD);
        if by_back {
            assert!(phone.back());
        } else {
            phone.tap_in_sheet("phone-report-who-sees");
        }
        assert_eq!(phone.window.focused(), None, "by back: {by_back}");
        assert!(phone.exists(SHEET));
        assert_eq!(phone.sent(), []);
    }
}

#[test]
fn nothing_can_be_done_while_it_is_on_its_way() {
    let mut phone = sheet(|dialog| {
        dialog.reason = Some(ReportReason::Insults);
        dialog.note = "Twice today".to_owned();
        dialog.sending = true;
    });
    for id in [SEND, CANCEL, "phone-report-reasons"] {
        assert!(phone.window.has_class(id, "dim"), "{id}");
    }
    for id in [SEND, CANCEL, "phone-report-reason-spam", NOTE] {
        phone.tap_in_sheet(id);
    }
    types(&mut phone, "!");
    assert_eq!(note(&phone), "Twice today");
    // Nor does any of the ways out of a sheet lose it.
    phone.tap((195.0, 60.0));
    assert!(phone.back(), "it is taken, and leaves nothing");
    let (x, y, width, _) = phone.in_sheet("sheet");
    let x = x + width / 2.0;
    phone.swipe((x, y + 30.0), (x, y + 500.0));
    assert_eq!(phone.sent(), []);
    assert_eq!(dialog(&phone).reason, Some(ReportReason::Insults));
    assert!(phone.exists(SHEET));
}

#[test]
fn a_refusal_stands_over_the_buttons_and_takes_nothing_away() {
    let words = "There are too many reports right now. Try again later.";
    let mut phone = sheet(|dialog| {
        dialog.reason = Some(ReportReason::Spam);
        dialog.note = "Twice today".to_owned();
        dialog.sending = true;
    });
    edit(&mut phone, |dialog| {
        dialog.sending = false;
        dialog.refused = Some(words.to_owned());
    });
    let danger = Tokens::for_light(phone.window.model.light()).danger_label;
    assert_eq!(ink(&mut phone, "phone-report-refused")[0], danger);
    assert_eq!(texts(&phone, "phone-report-refused"), [words]);
    let (who, line, send) = (
        phone.in_sheet("phone-report-who-sees"),
        phone.in_sheet("phone-report-refused"),
        phone.in_sheet(SEND),
    );
    assert!(who.1 + who.3 < line.1 && line.1 + line.3 < send.1);
    assert_eq!(note(&phone), "Twice today");
    phone.tap_in_sheet(SEND);
    assert_eq!(phone.sent(), [Command::AcceptPrompt]);

    // What is gone cannot be reported again.
    let mut phone = sheet(|dialog| {
        dialog.reason = Some(ReportReason::Spam);
        dialog.refused = Some("This message is not there any more.".to_owned());
        dialog.gone = true;
    });
    phone.tap_in_sheet(SEND);
    assert_eq!(phone.sent(), []);
}

/// The sheet waits for the party with what was written.
#[test]
fn a_lost_connection_takes_nothing_that_was_written() {
    let mut phone = sheet(|dialog| {
        dialog.reason = Some(ReportReason::Spam);
        dialog.note = "Twice today".to_owned();
    });
    lose(&mut phone);
    edit(&mut phone, |dialog| dialog.connected = false);
    phone.sent();
    assert!(phone.exists(SHEET));
    phone.tap_in_sheet(SEND);
    assert_eq!(phone.sent(), []);
    assert_eq!(note(&phone), "Twice today");
    edit(&mut phone, |dialog| dialog.connected = true);
    phone.tap_in_sheet(SEND);
    assert_eq!(phone.sent(), [Command::AcceptPrompt]);
}

#[test]
fn it_fits_every_window_with_long_names_and_wider_texts() {
    const LONG: &str = "Donaudampfschifffahrtsgesellschaft der Kapit\u{e4}ne zur See e. V.";
    for size in SIZES.into_iter().chain([SMALL]) {
        let mut phone = at_size(size, |dialog| {
            dialog.refused = Some("There are too many reports right now.".to_owned());
        });
        look(&mut phone, "a report", true);
        assert_eq!(cut_in_sheet(&phone), [] as [String; 0], "{size:?}");
        edit(&mut phone, |dialog| {
            LONG.clone_into(&mut dialog.name);
            LONG.clone_into(&mut dialog.party);
        });
        phone.wider_texts();
        look(&mut phone, "a report with wide texts", true);
        to_the_end(&mut phone);
        let end = end(size, safe_area(size));
        assert!(is_in_view(&mut phone, SEND, end), "{size:?}");
        assert!(is_in_view(&mut phone, CANCEL, end), "{size:?}");
        assert_eq!(restless(&mut phone), 0);
    }
}

/// Where the caret stands in the window, from its upper to its lower end. It
/// blinks: it is waited for.
fn caret(phone: &mut Phone) -> (f32, f32) {
    let accent = Tokens::for_light(phone.window.model.light()).accent;
    for _ in 0..20 {
        let quads = phone.window.tree.painted_quads();
        let caret = quads.iter().find(|quad| {
            let is_lit = matches!(quad.content, QuadContent::Rect { color, .. } if color == accent);
            is_lit && quad.width <= 3.0 && quad.height > 10.0
        });
        if let Some(caret) = caret {
            return (caret.y, caret.y + caret.height);
        }
        phone.advance(100);
    }
    panic!("the caret is painted");
}

#[test]
fn the_line_that_is_written_is_always_in_view() {
    for (size, scale) in [(SMALL, 1.0), (SMALL, 2.0), (SIZE, 1.0), (SIZE, 2.0)] {
        let mut phone = at_size(size, |_| {});
        phone.window.app.theme().set_text_scale(scale);
        phone.settle();
        if !is_in_view(&mut phone, NOTE, end(size, SAFE)) {
            to_the_end(&mut phone);
        }
        phone.tap_in_sheet(NOTE);
        phone.safe_area(KEYBOARD);
        let is_seen = |phone: &mut Phone, what: &str| {
            let (_, top, _, height) = phone.in_sheet("phone-report-note");
            let (from, to) = caret(phone);
            let is_inside = from >= top && to <= top + height;
            assert!(
                is_inside,
                "{size:?} x{scale}, {what}: {from}..{to} in {top}+{height}"
            );
            assert!(to <= end(size, KEYBOARD), "{size:?} x{scale}, {what}");
        };
        for line in ["Every", "evening", "late", "and", "loud"] {
            types(&mut phone, line);
            is_seen(&mut phone, line);
            phone.window.key("Enter");
            phone.settle();
            is_seen(&mut phone, "a new line");
        }
        // One that is longer than the field is wide goes on under itself.
        types(
            &mut phone,
            "the same song again and again until long after midnight",
        );
        is_seen(&mut phone, "a long line");
    }
}

/// What scrolls ends under the grabber, and does not pass through it.
#[test]
fn nothing_scrolls_through_the_grabber() {
    let mut phone = at_size(SMALL, |_| {});
    let top = phone.in_sheet("sheet").1;
    let title = phone.in_sheet("phone-sheet-title").1;
    assert!(close(title, top + 24.0));
    phone.scroll((160.0, 300.0), 60.0);
    let moved = phone.in_sheet("phone-sheet-title").1;
    assert!(close(moved, title - 60.0));
    let words = texts(&phone, SHEET);
    let quads = phone.window.tree.painted_quads();
    let cut_at = quads.iter().filter_map(|quad| match &quad.content {
        QuadContent::Text { text, .. } if words.contains(&text.to_string()) => Some(quad.clip),
        _ => None,
    });
    let mut seen = 0;
    for clip in cut_at {
        assert!(clip.active && clip.y >= top + 20.0, "{}", clip.y);
        seen += 1;
    }
    assert!(seen > 0);
}

#[test]
fn a_long_name_over_the_excerpt_takes_a_second_line_and_no_third() {
    const NAME: &str = "phone-report-about-name";
    let mut phone = at_size(SMALL, |_| {});
    let line = phone.in_sheet(NAME).3;
    let mut lines = |name: &str| {
        edit(&mut phone, |dialog| name.clone_into(&mut dialog.name));
        phone.in_sheet(NAME).3 / line
    };
    assert_eq!(lines("Alexander the Second of Lower Saxony"), 2.0);
    assert_eq!(lines(&"Alexander the Second ".repeat(6)), 2.0);
}

#[test]
fn everything_grows_with_the_texts_of_the_system() {
    let mut phone = at_size(SMALL, |_| {});
    let before = phone.in_sheet("phone-report-reason-explicit").3;
    assert_eq!(before, 48.0);
    assert_eq!(phone.in_sheet("phone-report-note").3, 72.0);
    twice_as_large(&mut phone);
    // A reason takes a second line, and is whole.
    let reason = phone.in_sheet("phone-report-reason-explicit").3;
    assert!(reason >= 88.0, "{reason}");
    // The field shows three whole lines.
    assert_eq!(phone.in_sheet("phone-report-note").3, 150.0);
    // Only what is seen can be found cut: the sheet is looked at on its way
    // to its end.
    for _ in 0..4 {
        assert_eq!(cut_in_sheet(&phone), [] as [String; 0]);
        phone.scroll((160.0, 100.0), 200.0);
    }
    let (send, cancel) = (phone.in_sheet(SEND), phone.in_sheet(CANCEL));
    assert!(send.3 >= 64.0 && cancel.3 >= 64.0, "{send:?} {cancel:?}");
    assert!(close(cancel.1, send.1 + send.3 + 10.0));
    to_the_end(&mut phone);
    assert!(is_in_view(&mut phone, CANCEL, end(SMALL, SAFE)));
}
