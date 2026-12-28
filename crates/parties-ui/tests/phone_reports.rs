//! The way to the reports on the phone, and the list of them.

mod common;

use common::{
    close,
    looks::{SIZES, cut, has_icon, ids, look, texts},
    phone::{Phone, SIZE},
    phone_reports::{list, list_at, many, party, report_at, row, twice_as_large},
    room::lose,
};
use parties_ui::{
    Command,
    commands::ReportCommand,
    components::icon::Icon,
    fixtures::{REPORT_IVAN, REPORT_MAKS, REPORT_SETTLED},
    model::{PartySettingsPage, ReportId, ReportRow, Reports, ReportsState, ShellState},
    theme::Tokens,
};

const MORE: &str = "phone-party-more";
const DOT: &str = "party-more-reports";
const MENU_ROW: &str = "phone-party-menu-reports";
const COUNT: &str = "phone-party-menu-reports-count";
const LIST: &str = "phone-reports-list";
const SETTLED: &str = "phone-reports-settled";
const FAILED: &str = "phone-reports-failed";
/// The smallest phone, and one that lies on its side.
const SMALL: (u32, u32) = (320, 568);

fn show(report: Option<ReportId>) -> Command {
    Command::Reports(ReportCommand::Show(report))
}

fn unread(state: &mut ShellState) {
    let pages = &mut state.party.access.pages;
    pages.retain(|page| *page != PartySettingsPage::Reports);
}

// --- The way there ---

#[test]
fn the_button_and_the_menu_say_how_many_are_open() {
    let mut phone = Phone::new(party());
    let (x, y, width, _) = phone.bounds(MORE);
    let dot = phone.bounds(DOT);
    assert_eq!((dot.2, dot.3), (9.0, 9.0));
    assert!(dot.0 > x + width / 2.0 && dot.0 + dot.2 < x + width && dot.1 > y);
    phone.press(MORE);
    assert_eq!(texts(&phone, MENU_ROW)[..2], ["Reports", "3"]);
    let muted = Tokens::for_light(phone.window.model.light()).text_muted;
    assert!(has_icon(&mut phone, MENU_ROW, Icon::Next, muted));
    // Over what there is to do for everybody.
    let (reports, code) = (
        phone.in_sheet(MENU_ROW),
        phone.in_sheet("phone-party-menu-code"),
    );
    assert_eq!(reports.3, 52.0);
    assert!(reports.1 + reports.3 < code.1);

    let mut counts = |open: u32| {
        phone.change(|state| state.party.access.open_reports = open);
        let said = phone.exists(COUNT).then(|| phone.window.text(COUNT));
        (phone.exists(DOT), said)
    };
    assert_eq!(counts(0), (false, None));
    assert_eq!(counts(1), (true, Some("1".to_owned())));
    assert_eq!(counts(120), (true, Some("99+".to_owned())));
}

/// The dot lies on the button, and a finger on it presses that.
#[test]
fn the_dot_does_not_take_the_finger_from_its_button() {
    let mut phone = Phone::new(party());
    let (x, y, width, height) = phone.bounds(DOT);
    phone.tap((x + width / 2.0, y + height / 2.0));
    assert_eq!(phone.sent(), [Command::TogglePartyMenu]);
    assert!(phone.exists("phone-party-menu"));
}

#[test]
fn only_who_may_read_reports_has_a_way_to_them() {
    let mut state = party();
    unread(&mut state);
    let mut phone = Phone::new(state);
    phone.press(MORE);
    assert!(phone.exists("phone-party-menu") && !phone.exists(MENU_ROW));

    // The row alone is reason enough for a menu.
    let mut state = party();
    state.party.owned = true;
    state.party.access.create_codes = false;
    let mut phone = Phone::new(state);
    phone.window.model.set_abilities(Default::default());
    phone.settle();
    assert!(phone.exists(MORE));
    phone.change(unread);
    assert!(!phone.exists(MORE));
}

#[test]
fn sheet_report_list_and_party_are_left_in_this_order() {
    let mut phone = Phone::new(party());
    phone.press(MORE);
    phone.sent();
    phone.tap_in_sheet(MENU_ROW);
    let opens = Command::ShowPartySettings(PartySettingsPage::Reports);
    assert_eq!(phone.sent(), [Command::CloseMenus, opens]);
    assert_eq!(phone.title(), "Reports");

    phone.press(&row(REPORT_MAKS));
    assert_eq!(phone.sent(), [show(Some(REPORT_MAKS))]);
    assert_eq!(phone.title(), "Report");
    phone.press("phone-report-kick");
    assert!(phone.exists("phone-question"));
    phone.sent();

    assert!(phone.back());
    assert_eq!(phone.sent(), [Command::CancelPrompt]);
    assert_eq!(phone.title(), "Report");
    assert!(phone.back());
    assert_eq!(phone.sent(), [show(None)]);
    assert_eq!(phone.title(), "Reports");
    assert!(phone.back());
    assert_eq!(phone.sent(), [Command::ClosePartySettings]);
    assert_eq!(phone.title(), "Night Shift");
}

#[test]
fn a_finger_from_the_edge_and_the_arrow_go_back_as_well() {
    let ways: [fn(&mut Phone); 2] = [
        |phone| phone.swipe((2.0, 400.0), (320.0, 400.0)),
        |phone| phone.press("phone-back"),
    ];
    for goes in ways {
        let mut phone = report_at(REPORT_MAKS, SIZE);
        phone.with_motion();
        goes(&mut phone);
        assert_eq!(phone.title(), "Reports");
        assert_eq!(phone.sent(), [show(None)]);
        goes(&mut phone);
        assert_eq!(phone.title(), "Night Shift");
        assert_eq!(phone.sent(), [Command::ClosePartySettings]);
    }
}

/// Before the core answers nothing opens, and what it answers late opens
/// nothing twice.
#[test]
fn a_slow_core_opens_one_page_for_two_taps() {
    let mut phone = list_at(party(), SIZE);
    phone.slow_core();
    phone.press(&row(REPORT_MAKS));
    phone.press(&row(REPORT_MAKS));
    assert_eq!(phone.title(), "Reports");
    while phone.answer_at_once(1) > 0 {}
    phone.settle();
    assert_eq!(phone.title(), "Report");
    assert!(phone.back());
    // The page stays gone while the state still has the report opened.
    phone.settle();
    assert_eq!(phone.title(), "Reports");
    phone.answer();
    assert_eq!(phone.title(), "Reports");
}

#[test]
fn a_right_that_is_taken_away_ends_at_the_party() {
    let refuse = |state: &mut ShellState| {
        let refused = &mut state.party.access.refused;
        refused.push(PartySettingsPage::Reports);
    };
    let ways: [fn(&mut ShellState); 2] = [unread, refuse];
    for lost in ways {
        for on_a_report in [false, true] {
            let mut phone = list_at(party(), SIZE);
            if on_a_report {
                phone.press(&row(REPORT_MAKS));
            }
            phone.change(lost);
            assert_eq!(phone.title(), "Night Shift");
            assert_eq!(phone.sent().last(), Some(&Command::ClosePartySettings));
        }
    }
}

#[test]
fn another_tab_leaves_the_list_where_it_was() {
    let mut state = party();
    many(&mut state.party_admin.reports, 300);
    let mut phone = list_at(state, SIZE);
    phone.scroll((195.0, 400.0), 2000.0);
    let rows = ids(&phone, "phone-report-row-");
    let id = rows[rows.len() / 2].clone();
    let before = phone.bounds(&id);
    phone.press("phone-tab-you");
    assert!(phone.sent().contains(&Command::ClosePartySettings));
    // The core lets go of the lists with the page, and loads them anew.
    let kept = phone.window.model.party_admin().reports;
    phone.change(|state| state.party_admin.reports = Reports::default());
    phone.press("phone-tab-parties");
    assert_eq!(phone.title(), "Reports");
    assert_eq!(phone.bounds(&id), before, "what it had is shown meanwhile");
    phone.sent();
    phone.press(&id);
    assert_eq!(phone.sent(), [], "the core knows nothing of it");
    phone.change(|state| state.party_admin.reports = kept);
    assert_eq!(phone.bounds(&id), before);
    phone.press(&id);
    let number = id.rsplit('-').next().and_then(|number| number.parse().ok());
    assert_eq!(phone.sent(), [show(number.map(ReportId))]);
}

#[test]
fn nothing_is_done_about_a_report_while_the_party_is_lost() {
    let mut phone = report_at(REPORT_MAKS, SIZE);
    lose(&mut phone);
    assert!(phone.exists("phone-connection-lost"));
    phone.sent();
    phone.press("phone-report-go");
    assert_eq!(phone.sent(), []);
    phone.change(|state| state.reconnecting = None);
    phone.press("phone-report-go");
    assert_eq!(phone.sent().len(), 1);
}

// --- The list ---

#[test]
fn a_row_says_who_why_and_when_and_what_of_it() {
    let mut phone = list(|_| {});
    let open = texts(&phone, &row(REPORT_MAKS));
    // The first is the letter in place of a picture.
    assert_eq!(open[1..4], ["Maks", "18:52", "Insults or threats"]);
    assert!(open[4].starts_with("You play like a bot."), "{open:?}");
    // A person: the note, and without one nothing.
    let person = texts(&phone, &row(REPORT_IVAN));
    assert!(person[4].starts_with("Plays loud music"), "{person:?}");
    phone.change(|state| {
        let rows = state.party_admin.reports.open.rows.iter_mut();
        rows.for_each(|row| row.excerpt.clear());
    });
    assert_eq!(texts(&phone, &row(REPORT_IVAN)).len(), 4);
    // A settled one says what became of it, and not what it was about.
    let settled = texts(&phone, &row(REPORT_SETTLED));
    assert_eq!(settled[4], "Nothing to do, says tuxick");
}

#[test]
fn the_two_lists_stand_as_they_are_drawn() {
    let mut phone = list(|_| {});
    let (_, top, _, _) = phone.bounds(LIST);
    let mut at = |id: &str| {
        let (_, y, _, height) = phone.bounds(id);
        (y - top, height)
    };
    assert_eq!(at(&row(REPORT_MAKS)), (40.0, 80.0));
    assert_eq!(at(&row(REPORT_IVAN)), (200.0, 80.0));
    assert_eq!(at(SETTLED), (280.0, 40.0));
    assert_eq!(at(&row(REPORT_SETTLED)), (320.0, 80.0));
    assert_eq!(at("phone-reports-settled-older"), (568.0, 52.0));
    assert_eq!(phone.window.text("phone-reports-open-count"), "3");
    let settled = texts(&phone, SETTLED);
    assert_eq!(settled, ["Settled, removed after 30 days"]);
    assert!(!phone.exists("phone-reports-open-older"));
}

#[test]
fn a_list_without_a_report_says_so_and_the_settled_one_stays_away() {
    let mut phone = list(|reports| {
        reports.open.rows.clear();
        reports.settled.rows.clear();
    });
    assert!(phone.exists("phone-reports-none") && !phone.exists(LIST));
    let words = texts(&phone, "phone-reports-none");
    let hint = "When a member reports a message or a person, it appears here.";
    assert_eq!(words, ["No reports", hint]);

    let mut state = party();
    state.party.access.open_reports = 0;
    state.party_admin.reports.open.rows.clear();
    let mut phone = list_at(state, SIZE);
    let none = phone.window.text("phone-reports-none-open");
    assert_eq!(none, "Nothing is open.");
    assert!(!phone.exists("phone-reports-open-count"));
    assert!(phone.exists(SETTLED));

    let mut phone = list(|reports| reports.settled.rows.clear());
    assert!(phone.exists(LIST) && !phone.exists(SETTLED));
}

#[test]
fn older_ones_are_asked_for_once() {
    let older = |settled| Command::Reports(ReportCommand::LoadOlder { settled });
    let mut phone = list(|reports| reports.open.has_older = true);
    phone.press("phone-reports-open-older");
    assert_eq!(phone.sent(), [older(false)]);
    phone.scroll((195.0, 400.0), 1000.0);
    phone.press("phone-reports-settled-older");
    assert_eq!(phone.sent(), [older(true)]);

    let mut phone = list(|reports| {
        reports.open.has_older = true;
        reports.open.loading_older = true;
    });
    phone.press("phone-reports-open-older");
    assert_eq!(phone.sent(), []);
}

#[test]
fn of_many_reports_those_near_the_view_are_built_and_can_all_be_reached() {
    let mut phone = list(|reports| many(reports, 1000));
    let mut most = 0;
    let mut seen = Vec::new();
    for _ in 0..180 {
        let mut rows = ids(&phone, "phone-report-row-");
        // The settled ones have numbers of one figure.
        rows.retain(|id| id.len() > "phone-report-row-1".len());
        most = most.max(rows.len());
        seen.extend(rows);
        phone.scroll((195.0, 400.0), 500.0);
    }
    assert!(most < 25, "{most} rows are built");
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 1000);
}

/// A report that comes in while the list is read moves nothing under the
/// eyes, and at the top it is seen.
#[test]
fn a_report_that_comes_in_leaves_the_view_where_it_was() {
    let comes = |state: &mut ShellState| {
        let rows = &mut state.party_admin.reports.open.rows;
        let new = ReportRow {
            id: ReportId(5000),
            ..rows[0].clone()
        };
        rows.insert(0, new);
    };
    let mut phone = list(|reports| many(reports, 100));
    phone.change(comes);
    let (_, top, ..) = phone.bounds(LIST);
    assert_eq!(phone.bounds("phone-report-row-5000").1 - top, 40.0);

    let mut phone = list(|reports| many(reports, 100));
    phone.scroll((195.0, 400.0), 3000.0);
    let rows = ids(&phone, "phone-report-row-");
    let id = &rows[rows.len() / 2];
    let before = phone.bounds(id);
    phone.change(comes);
    assert!(close(phone.bounds(id).1, before.1));
}

#[test]
fn the_list_is_where_it_was_after_a_report() {
    let mut phone = list(|reports| {
        let maks = reports.open.rows[0].clone();
        many(reports, 100);
        reports.open.rows.push(maks);
    });
    phone.scroll((195.0, 400.0), 7600.0);
    let id = row(REPORT_MAKS);
    let before = phone.bounds(&id);
    phone.press(&id);
    assert_eq!(phone.title(), "Report");
    assert!(phone.back());
    assert_eq!(phone.bounds(&id), before);
}

#[test]
fn it_fits_every_window_with_long_names_and_wider_texts() {
    const LONG: &str = "Donaudampfschifffahrtsgesellschaft der Kapit\u{e4}ne zur See e. V.";
    for size in SIZES.into_iter().chain([SMALL]) {
        let mut phone = list_at(party(), size);
        look(&mut phone, "the reports", true);
        let excerpts = |text: &String| text.starts_with("You play") || text.starts_with("Plays");
        let names: Vec<_> = cut(&phone)
            .into_iter()
            .filter(|text| !excerpts(text))
            .collect();
        assert!(
            names.iter().all(|text| text.len() > 25),
            "{size:?}: {names:?}"
        );
        phone.change(|state| {
            let rows = state.party_admin.reports.open.rows.iter_mut();
            rows.for_each(|row| LONG.clone_into(&mut row.name));
        });
        phone.wider_texts();
        look(&mut phone, "reports of long names", true);
        phone.change(|state| state.party_admin.reports.stale = true);
        look(&mut phone, "old reports", true);
        // All of the page goes away for the list, whose end is seen whole.
        phone.scroll((size.0 as f32 / 2.0, 200.0), 3000.0);
        assert!(phone.is_whole("phone-reports-settled-older"), "{size:?}");
        phone.change(|state| state.party_admin.reports = Reports::default());
        look(&mut phone, "reports that load anew", true);
        phone.change(|state| state.party_admin.reports.state = ReportsState::Failed);
        look(&mut phone, "reports that did not load", true);
    }
}

/// Every text of the rows that are built keeps to the width of the name on
/// top of it. One that goes on beyond is cut at the edge without a sign, and
/// `cut` does not see that.
fn texts_stay_in_their_column(phone: &Phone) {
    let nodes = common::audit::nodes(&phone.window.tree);
    let rows = ids(phone, "phone-report-row-");
    assert!(!rows.is_empty());
    for id in rows {
        let mut in_row = (0..nodes.len())
            .filter(|index| common::audit::is_in(&nodes, *index, &id))
            .map(|index| &nodes[index])
            // The letter of an avatar stands before the column.
            .filter(|node| node.is_text() && node.text.as_ref().is_some_and(|text| text.len() > 1));
        let name = in_row.next().expect("the name");
        let end = name.rect.x + name.rect.w;
        for node in in_row {
            let ends = node.rect.x + node.rect.w;
            assert!(
                ends <= end + 0.5,
                "{:?} ends at {ends}, not {end}",
                node.text
            );
        }
    }
}

/// What is still too long for the line says that it goes on.
#[test]
fn a_time_too_long_for_its_line_ends_in_an_ellipsis() {
    let long = "The day before yesterday";
    let mut state = party();
    for row in &mut state.party_admin.reports.open.rows {
        long.clone_into(&mut row.when_short);
    }
    let mut phone = list_at(state, SMALL);
    twice_as_large(&mut phone);
    assert!(cut(&phone).iter().any(|text| text == long));
    texts_stay_in_their_column(&phone);
}

/// A row is as high as its lines, however large they are drawn. The time gets
/// one of its own: the name has the whole width.
#[test]
fn a_row_grows_with_the_texts_of_the_system() {
    let mut phone = list_at(party(), SMALL);
    let of_yesterday = row(REPORT_IVAN);
    let says = |phone: &Phone, when: &str| texts(phone, &of_yesterday).iter().any(|it| it == when);
    assert!(says(&phone, "Yesterday 22:14"));
    twice_as_large(&mut phone);
    // Where the time has a line of its own, the day is enough.
    assert!(says(&phone, "Yesterday"));
    let id = row(REPORT_MAKS);
    let (_, top, _, height) = phone.bounds(&id);
    assert_eq!(height, 172.0);
    let nodes = common::audit::nodes(&phone.window.tree);
    for (index, node) in nodes.iter().enumerate() {
        if node.is_text() && common::audit::is_in(&nodes, index, &id) {
            let (y, h) = (node.rect.y, node.rect.h);
            assert!(y >= top && y + h <= top + height, "{:?}", node.text);
        }
    }
    texts_stay_in_their_column(&phone);
    let names = ["Maks", "IceTroll", "ivan", "Yesterday", "24 Dec 2026"];
    let is_cut = |phone: &Phone| cut(phone).iter().any(|text| names.contains(&&**text));
    assert!(!is_cut(&phone));
    // The title that takes two lines has room for them, and so has a button.
    phone.scroll((160.0, 300.0), 500.0);
    let title = phone.bounds(SETTLED);
    assert_eq!(title.3, 100.0);
    assert!(cut(&phone).iter().all(|text| !text.starts_with("Settled,")));
    assert!(!is_cut(&phone));
    texts_stay_in_their_column(&phone);
    phone.scroll((160.0, 300.0), 3000.0);
    assert_eq!(phone.bounds("phone-reports-settled-older").3, 68.0);
    phone.scroll((160.0, 300.0), -9000.0);

    // Over old lists the panel leaves with the first finger that scrolls.
    phone.change(|state| state.party_admin.reports.stale = true);
    let panel = phone.bounds(FAILED);
    phone.scroll((160.0, 300.0), panel.3 + 12.0);
    assert!(phone.is_whole(&id), "{panel:?}");
}
