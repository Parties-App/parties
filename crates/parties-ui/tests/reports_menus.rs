//! Headless tests of where "Report" stands and of the ways to the page of
//! the reports.

mod common;

use common::{
    Harness,
    audit::{cut_short, nodes, owner},
    close,
};
use parties_ui::{
    Command,
    commands::{AdminCommand, ReportCommand},
    fixtures::{self, Pictures},
    model::{
        Access, ChatItem, Delivery, MemberActions, MessageId, PartySettingsPage, Prompt,
        ReportSubject, ShellState, UserId,
    },
};

const MAKS: UserId = UserId(5);

fn party() -> ShellState {
    fixtures::glass_shell(&Pictures::none())
}

/// What the dialog that is open reports.
fn reported(shell: &Harness) -> Option<ReportSubject> {
    match shell.model.snapshot().prompt {
        Some(Prompt::Report(dialog)) => Some(dialog.subject),
        _ => None,
    }
}

/// A chat of three messages: of somebody else, one's own, and one of
/// somebody else that is not sent.
fn three_messages() -> ShellState {
    let mut state = party();
    let theirs = state.chat.message(MessageId(3)).expect("a message").clone();
    let with = |id, mine, delivery| {
        let mut message = theirs.clone();
        (message.id, message.mine, message.delivery) = (MessageId(id), mine, delivery);
        ChatItem::from(message)
    };
    state.chat.items = vec![
        with(31, false, Delivery::Sent),
        with(32, true, Delivery::Sent),
        with(33, false, Delivery::Sending),
    ];
    state
}

#[test]
fn only_a_message_of_somebody_else_that_was_sent_has_a_report() {
    let mut shell = Harness::with(three_messages());
    let heights: Vec<(bool, f32)> = [31, 32, 33]
        .into_iter()
        .map(|id| {
            shell
                .model
                .dispatch(Command::OpenMessageMenu(MessageId(id)));
            shell.pass();
            (
                shell.exists("message-menu-report"),
                shell.bounds("message-menu").3,
            )
        })
        .collect();
    let there: Vec<bool> = heights.iter().map(|(there, _)| *there).collect();
    assert_eq!(there, [true, false, false]);
    // The menu that has it is a row higher than the one that has not; one's
    // own message has "Edit" in its place.
    assert!(close(heights[0].1, heights[2].1 + 34.0), "{heights:?}");
    assert!(close(heights[1].1, heights[0].1), "{heights:?}");
}

#[test]
fn the_report_of_a_message_stands_after_pin_and_before_the_rule() {
    let mut shell = Harness::with(three_messages());
    shell
        .model
        .dispatch(Command::OpenMessageMenu(MessageId(31)));
    shell.pass();
    let pin = shell.bounds("message-menu-pin");
    let report = shell.bounds("message-menu-report");
    let delete = shell.bounds("message-menu-delete");
    assert!(close(report.1, pin.1 + 34.0));
    assert!(close(delete.1, report.1 + 34.0 + 9.0));
    shell.click("message-menu-report");
    assert!(!shell.exists("message-menu"));
    assert_eq!(
        reported(&shell),
        Some(ReportSubject::Message(MessageId(31)))
    );
}

#[test]
fn a_line_the_server_wrote_has_no_menu_to_report_from() {
    let mut shell = Harness::with(fixtures::glass_shell(&Pictures::none()));
    let lines = shell.model.snapshot().chat.items;
    for item in lines {
        // Only a message has a menu, and what the server wrote is none.
        if let ChatItem::Message(message) = item {
            assert_ne!(message.author_id, UserId(0));
        }
    }
    let before = shell.model.snapshot();
    let nobody = ReportSubject::Message(MessageId(4_000));
    shell
        .model
        .dispatch(Command::Reports(ReportCommand::Ask(nobody)));
    shell.pass();
    assert_eq!(shell.model.snapshot(), before);
}

#[test]
fn the_card_of_a_member_has_a_report_beside_the_mute() {
    let mut shell = Harness::with(party());
    shell.model.dispatch(Command::ToggleProfileCard(MAKS));
    shell.pass();
    let mute = shell.bounds("profile-card-mute");
    let report = shell.bounds("profile-card-report");
    assert_eq!((mute.2, report.2), (135.0, 135.0));
    assert_eq!(mute.1, report.1);
    assert!(close(report.0, mute.0 + 135.0 + 8.0));
    let height = shell.bounds("profile-card").3;
    // "Muted for me", the longer of its words, fits into the half as well.
    shell.click("profile-card-mute");
    assert!(shell.has_class("profile-card-mute", "on"));
    let drawn = nodes(&shell.tree);
    let cut = cut_short(&shell.tree, &drawn);
    let of_the_mute = |at: &usize| owner(&drawn, *at).contains("profile-card-mute");
    assert!(!cut.iter().any(of_the_mute));
    shell.click("profile-card-report");
    assert_eq!(reported(&shell), Some(ReportSubject::Member(MAKS)));
    assert!(!shell.exists("profile-card"), "the dialog takes its place");

    // Not on one's own card, and nowhere on a server without it: there the
    // mute has the whole line, and the card is as high.
    shell.model.dispatch(Command::CancelPrompt);
    shell.model.dispatch(Command::ToggleProfileCard(UserId(1)));
    shell.pass();
    assert!(!shell.exists("profile-card-report"));
    let mut state = party();
    state.party.access.takes_reports = false;
    let mut shell = Harness::with(state);
    shell.model.dispatch(Command::ToggleProfileCard(MAKS));
    shell.pass();
    assert!(!shell.exists("profile-card-report"));
    assert_eq!(shell.bounds("profile-card-mute").2, 278.0);
    assert_eq!(shell.bounds("profile-card").3, height);
}

#[test]
fn the_menu_of_a_member_has_a_report_before_what_removes_them() {
    let members = PartySettingsPage::Members;
    let toggle = |user| Command::Admin(AdminCommand::ToggleMemberMenu(user));
    let page = || fixtures::glass_party_settings(&Pictures::none(), members);
    // The frame opens the menu of Maks.
    let mut shell = Harness::with(page());
    let mute = shell.bounds("member-menu-mute");
    let report = shell.bounds("member-menu-report");
    let kick = shell.bounds("member-menu-kick");
    assert!(close(report.1, mute.1 + 34.0));
    assert!(close(kick.1, report.1 + 34.0 + 9.0));
    let height = shell.bounds("member-menu").3;
    assert!(close(height, 12.0 + 6.0 * 34.0 + 9.0), "{height}");
    shell.click("member-menu-report");
    assert_eq!(reported(&shell), Some(ReportSubject::Member(MAKS)));

    let mut state = page();
    state.party.access.takes_reports = false;
    let mut without = Harness::with(state);
    assert!(!without.exists("member-menu-report"));
    assert!(close(without.bounds("member-menu").3, height - 34.0));

    // Whoever may do nothing to a member can report them all the same; on
    // one's own row there is no "Report".
    let mut state = page();
    state.party_admin.members.menu = None;
    for row in &mut state.party_admin.members.rows {
        row.actions = MemberActions::default();
    }
    let mut shell = Harness::with(state);
    assert!(!shell.exists("member-row-1-more"));
    shell.model.dispatch(toggle(MAKS));
    shell.pass();
    assert!(shell.exists("member-menu-report"));
    assert!(close(shell.bounds("member-menu").3, 12.0 + 34.0));
}

/// The window with `open` reports, for whoever may read them.
fn with_open(open: u32) -> Harness {
    let mut state = party();
    state.party.access.open_reports = open;
    Harness::with(state)
}

#[test]
fn the_menu_of_the_party_leads_to_the_reports_and_counts_them() {
    let mut shell = with_open(3);
    assert!(shell.exists("party-more-reports"), "a dot on the button");
    let button = shell.bounds("party-menu");
    let dot = shell.bounds("party-more-reports");
    assert_eq!((dot.2, dot.3), (8.0, 8.0));
    assert!(close(dot.0 + dot.2, button.0 + button.2) && close(dot.1, button.1));

    shell.click("party-menu");
    let code = shell.bounds("party-menu-code");
    let reports = shell.bounds("party-menu-reports");
    let settings = shell.bounds("party-menu-settings");
    assert!(close(reports.1, code.1 + 34.0) && close(settings.1, reports.1 + 34.0));
    assert_eq!(shell.bounds("party-menu-list").3, 12.0 + 4.0 * 34.0);
    assert_eq!(shell.text("party-menu-reports-count"), "3");
    shell.click("party-menu-reports");
    let page = Some(PartySettingsPage::Reports);
    assert_eq!(shell.model.snapshot().party_settings, page);
    assert!(shell.exists("reports-open"));
}

#[test]
fn no_open_report_no_number_and_no_dot() {
    let mut shell = with_open(0);
    assert!(!shell.exists("party-more-reports"));
    shell.click("party-menu");
    assert!(shell.exists("party-menu-reports"));
    assert!(!shell.exists("party-menu-reports-count"));
    shell.click("party-menu-reports");
    assert!(!shell.exists("party-settings-reports-count"));

    let mut shell = with_open(140);
    shell.click("party-menu");
    assert_eq!(shell.text("party-menu-reports-count"), "99+");
}

#[test]
fn without_the_right_to_read_them_there_is_no_way_to_the_reports() {
    let mut state = party();
    let access = state.party.access;
    state.party.access = Access {
        pages: vec![PartySettingsPage::Members],
        open_reports: 0,
        ..access
    };
    let mut shell = Harness::with(state);
    assert!(!shell.exists("party-more-reports"));
    shell.click("party-menu");
    assert!(!shell.exists("party-menu-reports"));
    shell.click("party-menu-settings");
    assert!(!shell.exists("party-settings-reports"));
    // Reporting itself is there for everybody.
    assert!(shell.model.party().access.takes_reports);
}

#[test]
fn the_navigation_has_the_reports_between_the_codes_and_the_bans() {
    let mut shell = Harness::party_settings(PartySettingsPage::Reports);
    let codes = shell.bounds("party-settings-join-codes");
    let reports = shell.bounds("party-settings-reports");
    let bans = shell.bounds("party-settings-bans");
    assert!(close(reports.1, codes.1 + 38.0) && close(bans.1, reports.1 + 38.0));
    assert_eq!(shell.text("party-settings-reports-count"), "3");
}
