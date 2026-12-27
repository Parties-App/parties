//! Headless tests of the page of the reports: its lists, its states, and
//! the report that is opened.

mod common;

use std::time::{Duration, Instant};

use common::{Harness, close};
use lurq::app::events::ScrollPhase;
use parties_ui::{
    fixtures::{self, Pictures, REPORT_IVAN, REPORT_MAKS, REPORT_SETTLED},
    model::{
        ConfirmAction, MessageNow, OpenedReport, PartySettingsPage, Prompt, ReportActions,
        ReportId, Reports, ReportsState, ShellState, UserId,
    },
};

const MAKS: UserId = UserId(5);

/// The page with a report opened, in a window of the size of the design.
fn page(shown: Option<ReportId>) -> ShellState {
    fixtures::glass_reports(&Pictures::none(), shown)
}

fn with_reports(change: impl FnOnce(&mut Reports)) -> Harness {
    let mut state = page(None);
    change(&mut state.party_admin.reports);
    Harness::with(state)
}

/// The page with the report of Maks opened, and changed.
fn opened(change: impl FnOnce(&mut OpenedReport)) -> Harness {
    let mut state = page(Some(REPORT_MAKS));
    let shown = state.party_admin.reports.shown.as_mut();
    change(shown.expect("the report is opened"));
    Harness::with(state)
}

fn reports(shell: &Harness) -> Reports {
    shell.model.snapshot().party_admin.reports
}

fn shown(shell: &Harness) -> Option<ReportId> {
    reports(shell).shown.map(|shown| shown.id)
}

/// The window at another size than the harness draws.
fn at((width, height): (u32, u32), state: ShellState) -> Harness {
    let mut shell = Harness::with(state);
    shell.tree.resize(width, height);
    shell.pass();
    shell
}

// --- The lists ---

#[test]
fn the_open_and_the_settled_ones_have_a_card_each() {
    let mut shell = Harness::with(page(None));
    assert_eq!(shell.text("reports-open-count"), "3");
    let open = shell.bounds("reports-open");
    let settled = shell.bounds("reports-settled");
    assert!(close(settled.1, open.1 + open.3 + 12.0));
    let row = shell.bounds(&format!("report-{}", REPORT_MAKS.0));
    let next = shell.bounds("report-8");
    assert_eq!(row.3, 56.0);
    assert!(close(next.1, row.1 + 58.0));
    // Only the settled ones have more.
    assert!(!shell.exists("reports-open-older"));
    shell.click("reports-settled-older");
    assert!(!reports(&shell).settled.has_older);
    assert!(!shell.exists("reports-settled-older"));
}

#[test]
fn older_ones_on_their_way_turn_the_button_off() {
    let mut shell = with_reports(|reports| reports.settled.loading_older = true);
    assert!(shell.has_class("reports-settled-older", "inert"));
    shell.click("reports-settled-older");
    assert!(reports(&shell).settled.has_older, "nothing was asked for");
}

#[test]
fn without_reports_the_page_says_so() {
    let mut shell = with_reports(|reports| {
        reports.open.rows.clear();
        reports.settled.rows.clear();
    });
    assert!(shell.exists("reports-none"));
    assert!(!shell.exists("reports-open") && !shell.exists("reports-settled"));

    // None settled: only one card. None open: the card says it.
    let mut shell = with_reports(|reports| reports.settled.rows.clear());
    assert!(shell.exists("reports-open") && !shell.exists("reports-settled"));
    let mut state = page(None);
    state.party.access.open_reports = 0;
    state.party_admin.reports.open.rows.clear();
    let mut shell = Harness::with(state);
    assert!(shell.exists("reports-none-open") && shell.exists("reports-settled"));
    assert!(!shell.exists("reports-open-count"));
}

#[test]
fn loading_is_said_only_after_a_while() {
    let mut state = page(None);
    state.party_admin.reports = Reports::default();
    let mut shell = Harness::with(state);
    assert!(!shell.exists("reports-loading"));
    assert!(!shell.exists("reports-open") && !shell.exists("reports-none"));
    let later = Instant::now() + Duration::from_millis(600);
    shell.tree.tick_timers_at(later);
    shell.pass();
    assert!(shell.exists("reports-loading"));
}

#[test]
fn lists_that_did_not_load_can_be_tried_again() {
    let mut shell = with_reports(|reports| reports.state = ReportsState::Failed);
    assert!(shell.exists("reports-failed") && shell.exists("reports-retry"));
    assert!(!shell.exists("reports-open"));
    // The way on stands under the sentence, not at the far edge.
    let words = shell.bounds("reports-failed-text");
    let retry = shell.bounds("reports-retry");
    assert_eq!(retry.0, words.0);
    assert!(retry.1 >= words.1 + words.3 && retry.2 < 200.0);
}

#[test]
fn a_list_the_party_refused_is_not_drawn() {
    let mut state = page(Some(REPORT_MAKS));
    state.party.access.refused = vec![PartySettingsPage::Reports];
    let mut shell = Harness::with(state);
    assert_eq!(shell.text("reports-refused-text"), "You may not see this");
    assert!(!shell.exists("reports-open") && !shell.exists("report-panel"));
}

// --- Opening and closing ---

#[test]
fn a_row_opens_its_report_and_closes_it() {
    let mut shell = Harness::with(page(None));
    let (maks, ivan) = ("report-9", "report-7");
    shell.click(maks);
    assert_eq!(shown(&shell), Some(REPORT_MAKS));
    assert!(shell.has_class(maks, "current"));
    shell.click(ivan);
    assert_eq!(shown(&shell), Some(REPORT_IVAN));
    assert!(!shell.has_class(maks, "current"));
    shell.click(ivan);
    assert_eq!(shown(&shell), None);

    shell.click(maks);
    shell.click("report-close");
    assert_eq!(shown(&shell), None);
    // Escape closes the report, and only then the page.
    shell.click(maks);
    shell.key("Escape");
    assert_eq!(shown(&shell), None);
    let page = Some(PartySettingsPage::Reports);
    assert_eq!(shell.model.snapshot().party_settings, page);
}

#[test]
fn the_keyboard_walks_the_list_and_comes_back_to_the_row() {
    let mut shell = Harness::with(page(None));
    while shell.focused().as_deref() != Some("report-9") {
        shell.key("Tab");
    }
    shell.key("ArrowDown");
    assert_eq!(shell.focused().as_deref(), Some("report-8"));
    shell.key("Enter");
    assert_eq!(shown(&shell), Some(ReportId(8)));
    while shell.focused().as_deref() != Some("report-close") {
        shell.key("Tab");
    }
    shell.key("Enter");
    assert_eq!(shown(&shell), None);
    shell.pass();
    assert_eq!(shell.focused().as_deref(), Some("report-8"));
}

#[test]
fn the_report_stands_beside_the_list_or_over_it() {
    let mut wide = at((1440, 900), page(Some(REPORT_MAKS)));
    let panel = wide.bounds("report-panel");
    let open = wide.bounds("reports-open");
    assert_eq!(panel.2, 340.0);
    assert!(close(panel.0, open.0 + open.2 + 12.0) && close(panel.1, open.1));

    let mut narrow = at((1020, 700), page(Some(REPORT_MAKS)));
    let panel = narrow.bounds("report-panel");
    let open = narrow.bounds("reports-open");
    assert!(close(panel.0, open.0) && close(panel.2, open.2));
    assert!(close(open.1, panel.1 + panel.3 + 12.0));
    // Two halves: what was reported, and what to do.
    let person = narrow.bounds("report-name");
    let go = narrow.bounds("report-go");
    let delete = narrow.bounds("report-delete");
    assert!(go.0 > person.0 + person.2);
    assert_eq!(go.2, 260.0);
    assert!(close(delete.1, go.1 + 44.0), "one under the other");
}

#[test]
fn a_narrow_window_goes_to_the_top_when_a_report_opens() {
    let mut shell = at((1020, 640), page(None));
    let settled = format!("report-{}", REPORT_SETTLED.0);
    let top = shell.bounds("reports-open").1;
    let row = shell.bounds(&settled);
    shell.tree.mouse_move(row.0 + 40.0, row.1 + 10.0);
    shell
        .tree
        .scroll(row.0 + 40.0, row.1 + 10.0, 0.0, -200.0, ScrollPhase::Scroll);
    shell.pass();
    assert!(shell.bounds("reports-open").1 < top);
    shell.click(&settled);
    shell.pass();
    assert_eq!(shell.bounds("report-panel").1, top);
}

// --- One report ---

#[test]
fn a_report_of_a_message_has_everything_about_it() {
    let mut shell = opened(|_| {});
    assert_eq!(shell.text("report-name"), "Maks");
    for id in [
        "report-fact-reason",
        "report-fact-by",
        "report-fact-when",
        "report-fact-channel",
        "report-note-text",
        "report-message",
        "report-go",
        "report-delete",
        "report-kick",
        "report-ban",
        "report-dismiss",
        "report-deal-with",
    ] {
        assert!(shell.exists(id), "{id}");
    }
    assert!(
        shell
            .text("report-message-text")
            .starts_with("You play like a bot.")
    );
    assert_eq!(
        shell.text("report-settle-hint"),
        "When you are done, settle the report. Maks is not told."
    );
    assert!(!shell.exists("report-settled"));
}

#[test]
fn a_report_of_a_person_has_no_channel_and_no_message() {
    let mut shell = Harness::with(page(Some(REPORT_IVAN)));
    for id in ["report-fact-channel", "report-message", "report-go"] {
        assert!(!shell.exists(id), "{id}");
    }
    assert!(!shell.exists("report-delete"));
    assert!(shell.exists("report-kick") && shell.exists("report-dismiss"));

    let mut shell = opened(|report| report.note = String::new());
    assert!(!shell.exists("report-note-text"));
}

#[test]
fn a_deleted_message_and_a_hidden_channel_leave_no_buttons() {
    let mut shell = opened(|report| {
        report.actions.go_to_message = false;
        report.actions.delete_message = false;
        report.message.as_mut().expect("a message").now = MessageNow::Deleted;
    });
    assert!(shell.exists("report-message-deleted") && shell.exists("report-message-text"));
    assert!(!shell.exists("report-go") && !shell.exists("report-delete"));

    let mut shell = opened(|report| {
        report.actions.go_to_message = false;
        report.actions.delete_message = false;
        report.message.as_mut().expect("a message").now = MessageNow::Hidden;
    });
    assert!(!shell.exists("report-message-deleted"));
    assert!(!shell.exists("report-go") && !shell.exists("report-delete"));
}

#[test]
fn a_line_parts_what_can_be_done_from_what_was_reported() {
    let hidden = |report: &mut OpenedReport| {
        report.actions = ReportActions::default();
        report.message.as_mut().expect("a message").now = MessageNow::Hidden;
    };
    // Under a message stands what is done about it, with no line between.
    let mut shell = opened(|_| {});
    assert!(!shell.exists("report-line-0") && shell.exists("report-line-1"));
    // The person, or without a right to anything the settling, comes first.
    let mut shell = Harness::with(page(Some(REPORT_IVAN)));
    let (note, line, kick) = (
        shell.bounds("report-note-text"),
        shell.bounds("report-line-0"),
        shell.bounds("report-kick"),
    );
    assert!(note.1 + note.3 < line.1 && line.1 < kick.1);
    let mut shell = opened(hidden);
    assert!(shell.bounds("report-line-0").1 < shell.bounds("report-settle-hint").1);
    // In the narrow card nothing is over it.
    let mut narrow = at((1020, 700), page(Some(REPORT_IVAN)));
    assert!(!narrow.exists("report-line-0") && narrow.exists("report-line-1"));
    // A settled report has only its strip.
    let mut shell = Harness::with(page(Some(REPORT_SETTLED)));
    assert!(!shell.exists("report-line-0") && !shell.exists("report-line-1"));
}

#[test]
fn two_buttons_share_their_line_in_halves() {
    for size in [(1440, 900), (1020, 700)] {
        let mut shell = at(size, page(Some(REPORT_MAKS)));
        for (left, right) in [
            ("report-kick", "report-ban"),
            ("report-dismiss", "report-deal-with"),
        ] {
            let (left, right) = (shell.bounds(left), shell.bounds(right));
            assert_eq!((left.1, left.2), (right.1, right.2), "{size:?}");
            assert_eq!(left.0 + left.2 + 8.0, right.0, "{size:?}");
        }
    }
}

#[test]
fn kick_ban_and_delete_are_there_only_with_the_right_and_ask_first() {
    let mut shell = opened(|report| {
        report.actions.kick = false;
        report.actions.ban = false;
    });
    assert!(!shell.exists("report-kick") && !shell.exists("report-ban"));
    let mut shell = opened(|report| report.actions.ban = false);
    assert!(shell.exists("report-kick") && !shell.exists("report-ban"));

    for (button, action) in [
        ("report-kick", ConfirmAction::Kick(MAKS)),
        ("report-ban", ConfirmAction::Ban(MAKS)),
        ("report-delete", ConfirmAction::DeleteReported(REPORT_MAKS)),
    ] {
        let mut shell = opened(|_| {});
        shell.click(button);
        let prompt = shell.model.snapshot().prompt;
        let Some(Prompt::Confirm(question)) = prompt else {
            panic!("{button} asks first, and showed {prompt:?}");
        };
        assert_eq!(question.action, action);
        shell.click("prompt-cancel");
        assert_eq!(shown(&shell), Some(REPORT_MAKS));
        // And after the deed the report is still there, not settled.
        shell.click(button);
        shell.click("prompt-accept");
        assert_eq!(shown(&shell), Some(REPORT_MAKS), "{button}");
        assert!(!shell.exists(button), "{button} is done");
        assert!(shell.exists("report-deal-with"));
    }
}

#[test]
fn settling_moves_the_report_and_leaves_what_became_of_it() {
    let mut shell = opened(|_| {});
    shell.click("report-dismiss");
    let now = reports(&shell);
    assert!(now.open.rows.iter().all(|row| row.id != REPORT_MAKS));
    assert!(now.settled.rows.iter().any(|row| row.id == REPORT_MAKS));
    assert!(shell.exists("report-settled"));
    assert!(shell.text("report-settled-by").starts_with("tuxick, "));
    for id in [
        "report-delete",
        "report-kick",
        "report-ban",
        "report-dismiss",
    ] {
        assert!(!shell.exists(id), "{id}");
    }
    assert!(shell.exists("report-go"));
    assert_eq!(shell.text("reports-open-count"), "2");
}

#[test]
fn nothing_can_be_pressed_while_the_party_is_told_of_the_outcome() {
    let mut shell = opened(|report| report.settling = true);
    let before = shell.model.snapshot();
    for id in [
        "report-go",
        "report-delete",
        "report-kick",
        "report-ban",
        "report-dismiss",
        "report-deal-with",
    ] {
        assert!(shell.has_class(id, "inert"), "{id}");
        shell.click(id);
        assert_eq!(shell.model.snapshot(), before, "{id}");
    }
}

#[test]
fn a_long_message_scrolls_in_its_block_and_long_names_wrap() {
    let long = "A sentence that somebody wrote again and again. ".repeat(60);
    let mut shell = opened(|report| {
        report.message.as_mut().expect("a message").text = long.clone();
        report.name = "Somebody with quite a long name in this party".to_owned();
    });
    let block = shell.bounds("report-message");
    assert!(
        block.3 <= 24.0 + 16.0 + 8.0 + 220.0 + 8.0 + 18.0,
        "{block:?}"
    );
    assert!(shell.bounds("report-name").3 >= 36.0, "a second line");
    // The scrollbar has its place beside the text.
    let words = shell.bounds("report-message-text");
    let scrolls = shell.bounds("report-message-scroll");
    assert_eq!(words.0 + words.2 + 8.0, scrolls.0 + scrolls.2);
    assert_eq!(words.0 + words.2 + 12.0, block.0 + block.2);
}

#[test]
fn going_to_the_message_leaves_the_page() {
    let mut shell = opened(|_| {});
    shell.click("report-go");
    assert_eq!(shell.model.snapshot().party_settings, None);
}
