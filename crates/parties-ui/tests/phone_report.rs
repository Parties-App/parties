//! The page of one report on the phone: what was reported, and what can be
//! done about it.

mod common;

use common::{
    close,
    looks::{SIZES, cut, has_icon, ink, look, texts},
    phone::{Phone, SIZE},
    phone_reports::{edit, list, opened, report_at, row, twice_as_large},
};
use parties_ui::{
    Command,
    commands::{AdminCommand, ReportCommand},
    components::icon::Icon,
    fixtures::{REPORT_IVAN, REPORT_MAKS, REPORT_SETTLED},
    model::{
        CenterView, ConfirmAction, MessageNow, Prompt, ReportActions, ReportOutcome, UserId, View,
    },
    theme::Tokens,
};

const MAKS: UserId = UserId(5);
const GO: &str = "phone-report-go";
const DELETE: &str = "phone-report-delete";
const KICK: &str = "phone-report-kick";
const BAN: &str = "phone-report-ban";
const DEAL_WITH: &str = "phone-report-deal-with";
const DISMISS: &str = "phone-report-dismiss";
/// What can be pressed on the page, from the top down.
const DEEDS: [&str; 6] = [GO, DELETE, KICK, BAN, DEAL_WITH, DISMISS];

fn tokens(phone: &Phone) -> Tokens {
    Tokens::for_light(phone.window.model.light())
}

fn deeds(phone: &mut Phone) -> Vec<&'static str> {
    DEEDS.into_iter().filter(|id| phone.exists(id)).collect()
}

/// The value of a fact, unless it is absent.
fn fact(phone: &mut Phone, name: &str) -> Option<String> {
    let id = format!("phone-report-fact-{name}");
    phone.exists(&id).then(|| texts(phone, &id)[1].clone())
}

/// Scrolls the page until `id` is over the bars at its end.
fn reach(phone: &mut Phone, id: &str) {
    let (_, y, _, height) = phone.bounds(id);
    let below = y + height - 640.0;
    if below > 0.0 {
        phone.scroll((195.0, 400.0), below);
    }
}

fn press(phone: &mut Phone, id: &str) {
    reach(phone, id);
    phone.press(id);
}

fn question(phone: &Phone) -> Option<ConfirmAction> {
    match phone.window.model.prompt() {
        Some(Prompt::Confirm(confirm)) => Some(confirm.action),
        _ => None,
    }
}

#[test]
fn a_report_says_who_what_why_and_by_whom() {
    let mut phone = opened(|_| {});
    assert_eq!(phone.window.text("phone-report-name"), "Maks");
    assert!(
        phone
            .window
            .text("phone-report-standing")
            .starts_with("Member since")
    );
    let mut said = |name: &str| fact(&mut phone, name).unwrap_or_default();
    assert_eq!(said("reason"), "Insults or threats");
    assert_eq!(said("by"), "Sara");
    assert!(said("when").ends_with("18:52"));
    assert_eq!(said("channel"), "#general");
    assert!(said("note").starts_with("It is the third time"));
    let message = texts(&phone, "phone-report-message");
    assert_eq!(message[0], "The message when it was reported");
    assert!(message[1].ends_with("take your friend with you."));
    assert_eq!(message[2], "last-round.png");
    assert_eq!(deeds(&mut phone), DEEDS);
    // One panel each, and what takes something away is red.
    let tokens = tokens(&phone);
    for (id, sign) in [(DELETE, Icon::Trash), (KICK, Icon::Kick), (BAN, Icon::Ban)] {
        reach(&mut phone, id);
        assert_eq!(phone.bounds(id).3, 52.0, "{id}");
        assert!(has_icon(&mut phone, id, sign, tokens.danger_label), "{id}");
        assert_eq!(ink(&mut phone, id), [tokens.danger_label], "{id}");
    }
    for id in [GO, DEAL_WITH, DISMISS] {
        assert_eq!(phone.bounds(id).3, 52.0, "{id}");
    }
}

#[test]
fn what_a_report_has_not_is_absent() {
    let mut phone = report_at(REPORT_IVAN, SIZE);
    assert_eq!(fact(&mut phone, "channel"), None);
    assert!(!phone.exists("phone-report-message"));
    assert_eq!(deeds(&mut phone), [KICK, BAN, DEAL_WITH, DISMISS]);
    edit(&mut phone, |report| report.note.clear());
    assert_eq!(fact(&mut phone, "note"), None);

    // Who may do nothing about it can still settle it, without an empty
    // panel between.
    edit(&mut phone, |report| {
        report.actions = ReportActions::default()
    });
    assert_eq!(deeds(&mut phone), [DEAL_WITH, DISMISS]);
    assert!(!phone.exists("phone-report-deeds"));

    let mut phone = opened(|report| {
        report.channel = Some("One you cannot see".to_owned());
        report.actions.go_to_message = false;
        report.actions.delete_message = false;
    });
    assert_eq!(deeds(&mut phone), [KICK, BAN, DEAL_WITH, DISMISS]);
    let channel = fact(&mut phone, "channel");
    assert_eq!(channel.as_deref(), Some("One you cannot see"));
    assert!(phone.exists("phone-report-message-text"));
    let body = tokens(&phone).text_body;
    assert_eq!(ink(&mut phone, "phone-report-message-text")[0], body);
}

#[test]
fn each_deed_asks_first_and_leaves_the_report_open() {
    for (id, asks, action) in [
        (
            DELETE,
            Command::Reports(ReportCommand::AskDeleteMessage(REPORT_MAKS)),
            ConfirmAction::DeleteReported(REPORT_MAKS),
        ),
        (
            KICK,
            Command::Admin(AdminCommand::KickMember(MAKS)),
            ConfirmAction::Kick(MAKS),
        ),
        (
            BAN,
            Command::Admin(AdminCommand::BanMember(MAKS)),
            ConfirmAction::Ban(MAKS),
        ),
    ] {
        let mut phone = opened(|_| {});
        press(&mut phone, id);
        assert_eq!(phone.sent(), [asks], "{id}");
        assert_eq!(question(&phone), Some(action), "{id}");
        assert!(phone.exists("phone-question"), "{id}");
        phone.tap_in_sheet("phone-question-accept");
        assert_eq!(phone.sent(), [Command::AcceptPrompt], "{id}");
        assert_eq!(phone.title(), "Report", "{id}");
        assert!(phone.exists(DEAL_WITH), "{id}: nothing settles it");
        // What was done cannot be done again.
        assert!(!phone.exists(id), "{id}");
        if id == DELETE {
            let words = texts(&phone, "phone-report-message-deleted");
            assert_eq!(words, ["The message was deleted."]);
            assert!(!phone.exists(GO) && phone.exists("phone-report-message-text"));
        }
    }
}

#[test]
fn a_report_is_settled_by_one_press_and_stays_on_the_screen() {
    for (id, outcome, words) in [
        (DEAL_WITH, ReportOutcome::DealtWith, "Dealt with"),
        (DISMISS, ReportOutcome::Dismissed, "Nothing to do"),
    ] {
        let mut phone = opened(|_| {});
        press(&mut phone, id);
        let settle = ReportCommand::Settle {
            report: REPORT_MAKS,
            outcome,
        };
        assert_eq!(phone.sent(), [Command::Reports(settle)]);
        let strip = texts(&phone, "phone-report-settled");
        assert_eq!(strip[0], words);
        assert!(strip[1].starts_with("tuxick, "), "{strip:?}");
        // The way to the message is left, and nothing else.
        assert_eq!(deeds(&mut phone), [GO]);
        assert!(phone.back());
        assert_eq!(phone.title(), "Reports");
        let settled = phone.bounds("phone-reports-settled").1;
        assert!(phone.bounds(&row(REPORT_MAKS)).1 > settled);
        assert_eq!(phone.window.text("phone-reports-open-count"), "2");
    }
}

#[test]
fn nothing_can_be_pressed_while_the_outcome_is_on_its_way() {
    let mut phone = opened(|report| report.settling = true);
    for id in DEEDS {
        assert!(phone.window.has_class(id, "dim"), "{id}");
        press(&mut phone, id);
    }
    assert_eq!(phone.sent(), []);
}

#[test]
fn a_settled_report_says_by_whom_and_offers_the_message_alone() {
    let mut phone = list(|_| {});
    phone.press(&row(REPORT_SETTLED));
    assert_eq!(texts(&phone, "phone-report-settled")[0], "Nothing to do");
    assert_eq!(deeds(&mut phone), [GO]);
    edit(&mut phone, |report| {
        report.actions.go_to_message = false;
        report.message.as_mut().expect("a message").now = MessageNow::Deleted;
    });
    assert_eq!(deeds(&mut phone), [] as [&str; 0]);
}

#[test]
fn the_message_is_shown_in_the_chat_and_the_list_waits_behind_its_tab() {
    let mut phone = opened(|_| {});
    press(&mut phone, GO);
    let go = ReportCommand::GoToMessage(REPORT_MAKS);
    assert_eq!(phone.sent(), [Command::Reports(go)]);
    let shown = phone.window.model.snapshot();
    assert_eq!(shown.center, CenterView::Chat);
    assert!(matches!(shown.switcher.view, View::Party(_)));
    assert!(phone.exists("phone-composer-input"), "{}", phone.title());
    phone.press("phone-tab-parties");
    assert_eq!(phone.title(), "Reports");
}

/// The message may be gone when the party is asked for it: the state stays
/// where it is, and so does the page.
#[test]
fn a_message_that_is_not_there_leaves_the_page() {
    let mut phone = opened(|_| {});
    phone.slow_core();
    press(&mut phone, GO);
    phone.forget();
    phone.settle();
    assert_eq!(phone.title(), "Report");
    assert!(phone.exists(GO));
}

#[test]
fn a_report_that_is_gone_ends_at_the_list() {
    let mut phone = opened(|_| {});
    phone.change(|state| {
        let reports = &mut state.party_admin.reports;
        reports.shown = None;
        reports.open.rows.remove(0);
    });
    assert_eq!(phone.title(), "Reports");
    assert!(!phone.exists(&row(REPORT_MAKS)));
}

/// While the page goes the state has no report any more.
#[test]
fn the_page_keeps_its_report_while_it_leaves() {
    let mut phone = opened(|_| {});
    phone.with_motion();
    phone.begin(|state| state.party_admin.reports.shown = None);
    phone.advance(60);
    assert!(phone.exists("phone-report-name"), "it is on its way out");
    phone.settle();
    assert!(!phone.exists("phone-report-name"));
}

#[test]
fn the_report_of_the_reader_says_nothing_of_who_is_not_told() {
    let mut phone = opened(|_| {});
    let hint = |phone: &mut Phone| phone.window.text("phone-report-settle-hint");
    let words = "When you are done, settle the report.";
    assert_eq!(hint(&mut phone), format!("{words} Maks is not told."));
    edit(&mut phone, |report| report.about_reader = true);
    assert_eq!(hint(&mut phone), words);
}

#[test]
fn it_fits_every_window_with_long_names_and_wider_texts() {
    const LONG: &str = "Donaudampfschifffahrtsgesellschaft der Kapit\u{e4}ne zur See e. V.";
    for size in SIZES.into_iter().chain([(320, 568)]) {
        let mut phone = report_at(REPORT_MAKS, size);
        look(&mut phone, "a report", false);
        edit(&mut phone, |report| {
            LONG.clone_into(&mut report.name);
            report.channel = Some(format!("#{LONG}"));
            report.message.as_mut().expect("a message").files = vec![format!("{LONG}.png")];
        });
        phone.wider_texts();
        // The names go on in another line, whatever their length.
        look(&mut phone, "a report of a long name", false);
        assert_eq!(cut(&phone), [] as [String; 0], "{size:?}");
        press_last(&mut phone);
    }
}

/// The end of the page can be scrolled to.
fn press_last(phone: &mut Phone) {
    let at = phone.bounds("phone-report-name");
    phone.scroll((at.0 + 10.0, at.1 + 5.0), 5000.0);
    phone.sent();
    phone.press(DISMISS);
    assert_eq!(phone.sent().len(), 1, "it is in reach");
}

#[test]
fn the_buttons_grow_with_the_texts_of_the_system() {
    let mut phone = report_at(REPORT_MAKS, (320, 568));
    twice_as_large(&mut phone);
    // The bars and the heads of the pages are not of this page.
    let page = texts(&phone, "phone-report");
    // Only what is seen can be found cut.
    for _ in 0..8 {
        let cut: Vec<_> = cut(&phone)
            .into_iter()
            .filter(|text| page.contains(text))
            .collect();
        assert_eq!(cut, [] as [String; 0]);
        phone.scroll((160.0, 250.0), 200.0);
    }
    // The name of a fact stands over it, or it would break within a word.
    let fact = phone.bounds("phone-report-fact-reason");
    let name = phone.bounds("phone-report-fact-reason-name");
    assert_eq!(name.2, fact.2);
    for id in [GO, DEAL_WITH, DISMISS] {
        assert!(phone.bounds(id).3 >= 64.0, "{id}");
    }
    let (hint, first) = (
        phone.bounds("phone-report-settle-hint"),
        phone.bounds(DEAL_WITH),
    );
    assert!(close(first.1, hint.1 + hint.3 + 10.0));
}
