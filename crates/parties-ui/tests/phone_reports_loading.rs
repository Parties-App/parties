//! The list of the reports on the phone while it is on its way, when it did
//! not come, and when it comes anew.

mod common;

use common::{
    close,
    looks::{ids, ink, look, texts},
    phone::{Phone, SIZE},
    phone_reports::{list, list_at, many, party, row},
    room::lose,
};
use parties_ui::{
    Command,
    commands::ReportCommand,
    fixtures::REPORT_MAKS,
    model::{PartyId, PartySettingsPage, Reports, ReportsState, ShellState},
    theme::Tokens,
};

const LIST: &str = "phone-reports-list";
const ROWS: &str = "phone-reports-rows";
const WAITS: &str = "phone-reports-loading";
const FAILED: &str = "phone-reports-failed";
const RETRY: &str = "phone-reports-retry";

#[test]
fn that_the_page_waits_is_said_after_a_while() {
    let mut phone = list_at(party(), SIZE);
    phone.back();
    phone.change(|state| state.party_admin.reports = Reports::default());
    opens_anew(&mut phone, "it was left");
}

/// Opens the page from the party. It has nothing to show, and says after a
/// while that it waits.
fn opens_anew(phone: &mut Phone, what: &str) {
    phone.press("phone-party-more");
    let (x, y, width, height) = phone.in_sheet("phone-party-menu-reports");
    phone.touch((x + width / 2.0, y + height / 2.0));
    phone.advance(0);
    phone.advance(500);
    assert!(!phone.exists(LIST) && !phone.exists(WAITS), "{what}");
    assert!(!phone.exists("phone-reports-none"), "{what}");
    phone.advance(200);
    assert_eq!(
        phone.window.text(WAITS),
        "Loading reports\u{2026}",
        "{what}"
    );
}

/// What the page had stands there until the lists have come anew. Nothing can
/// be done with it: the core does not hold it any more.
#[test]
fn old_lists_that_load_anew_are_dim_and_deaf_and_say_so_after_a_while() {
    let mut phone = list(|reports| {
        many(reports, 100);
        reports.settled.has_older = true;
    });
    phone.scroll((195.0, 400.0), 1000.0);
    let rows = ids(&phone, "phone-report-row-");
    let id = rows[rows.len() / 2].clone();
    let before = phone.bounds(&id);
    let middle = |(x, y, width, height)| (x + width / 2.0, y + height / 2.0);
    let kept = phone.window.model.party_admin().reports;
    phone.begin(|state| state.party_admin.reports = Reports::default());
    assert!(phone.window.has_class(ROWS, "dim"));
    phone.touch(middle(before));
    phone.advance(500);
    assert!(!phone.exists(WAITS));
    phone.advance(200);
    assert_eq!(texts(&phone, WAITS), ["Loading reports\u{2026}"]);
    assert!(!phone.window.has_class(WAITS, "dim"));
    assert_eq!(
        phone.bounds(&id),
        before,
        "nothing makes room for the words"
    );
    // They float over the middle of the list, and a finger goes through them.
    let (list, words) = (phone.bounds(LIST), phone.bounds(WAITS));
    assert!(close(words.1, list.1 + 12.0) && close(words.3, 36.0));
    assert!(close(words.0 + words.2 / 2.0, list.0 + list.2 / 2.0));
    phone.tap(middle(before));
    assert_eq!(phone.sent(), []);
    assert_eq!(phone.title(), "Reports");
    phone.scroll(middle(words), 160.0);
    assert!(close(phone.bounds(&id).1, before.1 - 160.0));
    phone.scroll((195.0, 400.0), 20000.0);
    phone.press("phone-reports-settled-older");
    assert_eq!(phone.sent(), []);

    phone.change(|state| state.party_admin.reports = kept);
    assert!(!phone.exists(WAITS) && !phone.window.has_class(ROWS, "dim"));
    phone.press("phone-reports-settled-older");
    assert_eq!(phone.sent().len(), 1);
    // One that the core still holds stays as it is while it loads.
    phone.change(|state| state.party_admin.reports.loading = true);
    assert!(!phone.exists(WAITS) && !phone.window.has_class(ROWS, "dim"));

    // They do not come: there is nothing left that could be used.
    phone.change(|state| state.party_admin.reports = Reports::default());
    phone.change(|state| state.party_admin.reports.state = ReportsState::Failed);
    assert!(phone.exists(FAILED) && !phone.exists(LIST) && !phone.exists(WAITS));
}

/// Whoever may not read the reports any more keeps none of them, not even on
/// the page that leaves, nor for when they may again.
#[test]
fn old_lists_go_with_the_right_to_read_them() {
    let lose = |state: &mut ShellState| {
        let pages = &mut state.party.access.pages;
        pages.retain(|page| *page != PartySettingsPage::Reports);
        state.party_admin.reports = Reports::default();
    };
    for behind_a_tab in [false, true] {
        let mut phone = list_at(party(), SIZE);
        let access = phone.window.model.party().access;
        if behind_a_tab {
            phone.press("phone-tab-you");
        }
        phone.begin(lose);
        assert!(!phone.exists(&row(REPORT_MAKS)), "{behind_a_tab}");
        // It comes back while the page is still on its way out.
        phone.change(|state| state.party.access = access);
        if behind_a_tab {
            phone.press("phone-tab-parties");
        }
        assert_eq!(phone.title(), "Night Shift");
        opens_anew(&mut phone, "the right was gone");
    }
}

#[test]
fn old_lists_go_with_the_party() {
    for other in [Some(PartyId(77)), None] {
        for behind_a_tab in [false, true] {
            let mut phone = list_at(party(), SIZE);
            let connected = phone.window.model.switcher().connected;
            if behind_a_tab {
                phone.press("phone-tab-you");
            }
            phone.begin(|state| {
                state.switcher.connected = other;
                state.party_admin.reports = Reports::default();
            });
            assert!(!phone.exists(&row(REPORT_MAKS)), "{other:?}");
            phone.change(|state| state.switcher.connected = connected);
            if behind_a_tab {
                phone.press("phone-tab-parties");
            }
            assert!(!phone.exists(LIST), "{other:?}, {behind_a_tab}");
        }
    }
}

#[test]
fn an_empty_page_that_loads_anew_gives_way_to_the_words() {
    let mut phone = list(|reports| {
        reports.open.rows.clear();
        reports.settled.rows.clear();
    });
    phone.begin(|state| state.party_admin.reports = Reports::default());
    phone.advance(500);
    assert!(phone.exists("phone-reports-none") && !phone.exists(WAITS));
    phone.advance(200);
    assert!(!phone.exists("phone-reports-none") && phone.exists(WAITS));
}

/// The panel of the loss dims the whole page: the list is not dimmed twice,
/// and nothing is on its way.
#[test]
fn a_list_is_dimmed_once_while_the_party_is_lost() {
    let mut phone = list_at(party(), SIZE);
    lose(&mut phone);
    phone.change(|state| state.party_admin.reports = Reports::default());
    assert!(phone.exists(&row(REPORT_MAKS)) && !phone.exists(WAITS));
    assert!(phone.window.has_class("phone-page", "dim"));
    assert!(!phone.window.has_class(ROWS, "dim"));
    phone.change(|state| state.reconnecting = None);
    assert!(!phone.window.has_class("phone-page", "dim"));
    assert!(phone.exists(WAITS) && phone.window.has_class(ROWS, "dim"));
}

/// The panel over old lists scrolls away with them, and neither its coming nor
/// its going moves what is read.
#[test]
fn lists_that_did_not_load_again_stay_where_they_were() {
    let is_old = |phone: &mut Phone, stale| {
        phone.change(|state| state.party_admin.reports.stale = stale);
    };
    let mut phone = list(|reports| many(reports, 100));
    let top = phone.bounds(LIST).1;
    is_old(&mut phone, true);
    assert_eq!(phone.bounds(FAILED).1, top, "at the top it is seen");
    is_old(&mut phone, false);
    assert_eq!(phone.bounds(LIST).1, top);

    phone.scroll((195.0, 400.0), 3000.0);
    let rows = ids(&phone, "phone-report-row-");
    let id = &rows[rows.len() / 2];
    let before = phone.bounds(id).1;
    is_old(&mut phone, true);
    assert!(close(phone.bounds(id).1, before));
    assert!(phone.bounds(FAILED).1 < 0.0);
    is_old(&mut phone, false);
    assert!(close(phone.bounds(id).1, before));

    // They load anew: it is said in the place of the sentence, and not twice.
    // At 180 % it takes a line less than the sentence.
    const SMALL: (u32, u32) = (320, 568);
    for (size, scale) in [(SIZE, 1.0), (SMALL, 1.0), (SMALL, 1.8), (SMALL, 2.0)] {
        let mut state = party();
        many(&mut state.party_admin.reports, 100);
        state.party_admin.reports.stale = true;
        let mut phone = list_at(state, size);
        phone.window.app.theme().set_text_scale(scale);
        phone.settle();
        let first = ids(&phone, "phone-report-row-").remove(0);
        let places = |phone: &mut Phone| [FAILED, RETRY, LIST, &first].map(|id| phone.bounds(id));
        let before = places(&mut phone);
        let stands = |phone: &mut Phone, when: &str| {
            for (now, before) in places(phone).into_iter().zip(before) {
                let is_there = close(now.1, before.1) && close(now.3, before.3);
                assert!(is_there, "{size:?} x{scale}, {when}: {now:?}, {before:?}");
            }
        };
        let failed = "The reports did not load.";
        phone.begin(|state| state.party_admin.reports = Reports::default());
        phone.advance(500);
        assert_eq!(texts(&phone, FAILED), [failed, "Try again"]);
        stands(&mut phone, "before it is said");
        phone.advance(200);
        let loads = "Loading reports\u{2026}";
        assert_eq!(texts(&phone, FAILED), [loads, "Try again"]);
        stands(&mut phone, "as it is said");
        let everywhere = texts(&phone, "phone-front");
        assert_eq!(everywhere.iter().filter(|text| **text == loads).count(), 1);
        let (words, button) = (phone.bounds(WAITS), phone.bounds(RETRY));
        assert!(words.1 >= before[0].1 && words.1 + words.3 <= button.1);
        if scale == 1.0 {
            // The heads and the strip do not grow.
            look(&mut phone, "old reports that load anew", true);
        }
        // They are not asked for once more.
        phone.sent();
        phone.press(RETRY);
        assert_eq!(phone.sent(), []);
    }
}

#[test]
fn lists_that_did_not_load_can_be_asked_for_again() {
    let load = Command::Reports(ReportCommand::Load);
    let mut phone = list(|reports| reports.state = ReportsState::Failed);
    assert!(!phone.exists(LIST));
    let words = texts(&phone, FAILED);
    assert_eq!(words, ["The reports did not load.", "Try again"]);
    let text = Tokens::for_light(phone.window.model.light()).text;
    assert_eq!(ink(&mut phone, FAILED)[0], text);
    phone.press(RETRY);
    assert_eq!(phone.sent(), std::slice::from_ref(&load));
    assert!(phone.exists(LIST) && !phone.exists(FAILED));

    // Old ones stay under it, and go on to be opened.
    let mut phone = list(|reports| reports.stale = true);
    let (failed, rows) = (phone.bounds(FAILED), phone.bounds(LIST));
    assert!(close(rows.1, failed.1 + failed.3 + 12.0));
    phone.press(RETRY);
    assert_eq!(phone.sent(), [load]);
    let mut phone = list(|reports| {
        reports.stale = true;
        reports.loading = true;
    });
    phone.press(RETRY);
    assert_eq!(phone.sent(), [], "they are on their way");
    phone.press(&row(REPORT_MAKS));
    assert_eq!(phone.title(), "Report");
}
