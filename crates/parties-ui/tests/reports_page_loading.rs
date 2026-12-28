//! The page of the reports while its lists are on their way, when they did not
//! come, and when they come anew.

mod common;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::{
    Harness, close,
    reports_page::{page, reports, with_reports},
};
use parties_ui::{
    Command, ShellModel,
    fixtures::REPORT_MAKS,
    model::{PartyId, PartySettingsPage, Reconnecting, Reports, ReportsState, ShellState},
};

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

/// The old lists stay under the way to ask for them again.
#[test]
fn lists_that_did_not_load_again_stay_and_can_be_tried_again() {
    let mut shell = with_reports(|reports| reports.stale = true);
    let (failed, open) = (shell.bounds("reports-failed"), shell.bounds("reports-open"));
    assert!(close(open.1, failed.1 + failed.3 + 12.0));
    shell.click("reports-retry");
    assert!(!reports(&shell).stale && !shell.exists("reports-failed"));

    let mut shell = with_reports(|reports| {
        reports.stale = true;
        reports.loading = true;
    });
    assert!(shell.has_class("reports-retry", "inert"));
    shell.click("reports-retry");
    assert!(reports(&shell).stale, "they are on their way already");
    // Old lists without a report are not "No reports".
    let mut shell = with_reports(|reports| {
        reports.stale = true;
        reports.open.rows.clear();
        reports.settled.rows.clear();
    });
    assert!(shell.exists("reports-retry") && !shell.exists("reports-none"));
}

/// The window on the page with its commands, which the core of the fixtures
/// does not get: nothing they would do is what is asked for here.
fn heard(state: ShellState) -> (Harness, Arc<Mutex<Vec<Command>>>) {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let asked = Arc::clone(&sent);
    let hear = move |_: &ShellModel, command| asked.lock().unwrap().push(command);
    let model = ShellModel::with_handler(state, Arc::new(hear));
    (Harness::on_model(model, false), sent)
}

fn change(shell: &mut Harness, change: impl FnOnce(&mut ShellState)) {
    let mut state = shell.model.snapshot();
    change(&mut state);
    shell.model.apply(state);
    shell.pass();
}

/// After the loss of the connection and after another page of the settings:
/// what the page had stands there until the lists have come anew.
#[test]
fn old_lists_that_load_anew_take_nothing_and_say_so_after_a_while() {
    let (mut shell, sent) = heard(page(Some(REPORT_MAKS)));
    let row = format!("report-{}", REPORT_MAKS.0);
    let (before, kept) = (shell.bounds(&row), reports(&shell));
    change(&mut shell, |state| {
        state.party_settings = Some(PartySettingsPage::Overview)
    });
    assert!(!shell.exists("reports-open"));
    change(&mut shell, |state| {
        state.party_settings = Some(PartySettingsPage::Reports);
        state.party_admin.reports = Reports::default();
    });
    // The opened report was let go of with the rest.
    assert!(shell.exists(&row) && !shell.exists("report-panel"));
    assert!(shell.exists("reports-settled") && !shell.exists("reports-loading"));
    shell.click(&row);
    shell.click("reports-settled-older");
    assert_eq!(*sent.lock().unwrap(), []);
    let at = shell.bounds(&row);
    let later = Instant::now() + Duration::from_millis(600);
    shell.tree.tick_timers_at(later);
    shell.pass();
    // At the end of the head of the first card.
    let (card, words) = (
        shell.bounds("reports-open"),
        shell.bounds("reports-loading"),
    );
    assert!(close(words.0 + words.2, card.0 + card.2 - 28.0));
    assert!(words.1 > card.1 && words.1 + words.3 < at.1);
    assert_eq!(shell.bounds(&row), at, "nothing makes room for them");
    assert_eq!(shell.text("reports-loading"), "Loading reports\u{2026}");

    change(&mut shell, |state| state.party_admin.reports = kept);
    assert!(!shell.exists("reports-loading"));
    assert_eq!(shell.bounds(&row), before);
    shell.click(&row);
    assert_eq!(sent.lock().unwrap().len(), 1);
}

/// The page begins as if it had never been there: it says that it loads, and
/// has nothing of before under that.
fn begins_anew(shell: &mut Harness, what: &str) {
    let lists = ["reports-open", "reports-settled"];
    let is_empty = |shell: &mut Harness| lists.iter().all(|id| !shell.exists(id));
    assert!(is_empty(shell), "{what}");
    let later = Instant::now() + Duration::from_millis(600);
    shell.tree.tick_timers_at(later);
    shell.pass();
    assert!(is_empty(shell) && shell.exists("reports-loading"), "{what}");
}

/// Whoever may not read the reports any more keeps none of them, not even
/// for when they may again. So it is with those of a party that was left.
#[test]
fn old_lists_go_with_the_right_to_read_them_and_with_the_party() {
    type Change = fn(&mut ShellState);
    let losses: [(&str, Change); 4] = [
        ("the right is gone", |state| {
            let pages = &mut state.party.access.pages;
            pages.retain(|page| *page != PartySettingsPage::Reports);
        }),
        ("the party refused the lists", |state| {
            let refused = &mut state.party.access.refused;
            refused.push(PartySettingsPage::Reports);
        }),
        ("another party", |state| {
            state.switcher.connected = Some(PartyId(77))
        }),
        ("no party", |state| state.switcher.connected = None),
    ];
    for (what, lose) in losses {
        for seen_from in [PartySettingsPage::Reports, PartySettingsPage::Overview] {
            let mut shell = Harness::with(page(None));
            let (access, connected) = {
                let state = shell.model.snapshot();
                (state.party.access, state.switcher.connected)
            };
            change(&mut shell, |state| {
                state.party_settings = Some(seen_from);
                state.party_admin.reports = Reports::default();
            });
            change(&mut shell, lose);
            assert!(!shell.exists("reports-open"), "{what}");
            change(&mut shell, |state| {
                state.party_settings = Some(PartySettingsPage::Reports);
                state.party.access = access;
                state.switcher.connected = connected;
            });
            begins_anew(&mut shell, &format!("{what}, seen from {seen_from:?}"));
        }
    }
}

/// Nothing is on its way then, and the notice of the window says why.
#[test]
fn old_lists_do_not_say_that_they_load_while_the_connection_is_lost() {
    let mut shell = Harness::with(page(None));
    let waits = |shell: &mut Harness| {
        let later = Instant::now() + Duration::from_millis(600);
        shell.tree.tick_timers_at(later);
        shell.pass();
        shell.exists("reports-loading")
    };
    change(&mut shell, |state| {
        state.reconnecting = Some(Reconnecting {
            party_id: state.switcher.connected,
            party: state.party.name.clone(),
            attempt: 1,
            next_try: String::new(),
            rejoin: None,
        });
        state.party_admin.reports = Reports::default();
    });
    assert!(!waits(&mut shell) && shell.exists("reports-open"));
    change(&mut shell, |state| state.reconnecting = None);
    assert!(!shell.exists("reports-loading"));
    assert!(waits(&mut shell) && shell.exists("reports-open"));
}

#[test]
fn an_empty_page_that_loads_anew_gives_way_to_the_words() {
    let mut shell = with_reports(|reports| {
        reports.open.rows.clear();
        reports.settled.rows.clear();
    });
    change(&mut shell, |state| {
        state.party_admin.reports = Reports::default()
    });
    assert!(shell.exists("reports-none"));
    let later = Instant::now() + Duration::from_millis(600);
    shell.tree.tick_timers_at(later);
    shell.pass();
    assert!(shell.exists("reports-loading") && !shell.exists("reports-none"));
}
