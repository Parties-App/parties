//! The page of the reports, its lists and the report that is opened.

use super::*;

#[test]
fn the_page_loads_when_it_opens_and_when_the_number_changes() {
    let mut sources = reading();
    let (mut view, _) = page_with_reports(&sources);
    let listed = page(&view, &sources);
    assert_eq!(
        (ids(&listed.open), ids(&listed.settled)),
        (vec![21, 20], vec![])
    );
    assert_eq!(finish_turn(&mut view, &sources), [], "nothing polls");

    data(&mut sources).reports.open = 3;
    let again = one(finish_turn(&mut view, &sources));
    assert_eq!(
        again.call,
        ReportCall::Load {
            open: 2,
            settled: 0,
            shown: Some(21)
        }
    );
    // One at a time, and what is there stays until the answer.
    data(&mut sources).reports.open = 4;
    assert_eq!(finish_turn(&mut view, &sources), []);
    assert_eq!(ids(&page(&view, &sources).open), [21, 20]);
    let open = vec![wire(22, false), wire(21, true), wire(20, false)];
    answer(&mut view, &sources, &again, loaded(open, Vec::new()));
    assert_eq!(opened_report(&view, &sources).id, ReportId(21));
    one(finish_turn(&mut view, &sources));
}

#[test]
fn an_opened_report_says_who_what_and_where() {
    let sources = reading();
    let (mut view, _) = page_with_reports(&sources);
    let about_message = opened_report(&view, &sources);
    assert_eq!(about_message.name, "Jonas");
    assert_eq!(about_message.reporter, "Ada");
    assert_eq!(about_message.reason, ReportReason::Insults);
    assert_eq!(about_message.channel.as_deref(), Some("#general"));
    let kept = about_message.message.expect("the message");
    assert_eq!(
        (kept.text.as_str(), kept.now),
        ("You idiot", MessageNow::There)
    );
    let actions = about_message.actions;
    assert!(actions.go_to_message && actions.delete_message);
    // The user may neither kick nor ban.
    assert!(!actions.kick && !actions.ban);

    report(&mut view, &sources, ReportCommand::Show(Some(ReportId(20))));
    let about_person = opened_report(&view, &sources);
    assert_eq!((about_person.channel, about_person.message), (None, None));
    assert!(!about_person.actions.go_to_message);
    report(&mut view, &sources, ReportCommand::Show(None));
    assert_eq!(page(&view, &sources).shown, None);
}

#[test]
fn a_member_who_left_a_hidden_channel_and_a_deleted_message_are_said() {
    let mut sources = reading();
    data(&mut sources).server_permissions |= Permissions::KICK_MEMBERS | Permissions::BAN_MEMBERS;
    let party = data(&mut sources);
    party.roles = table(vec![role(40, "Mod", 9, Permissions::EMPTY)], |role| role.id);
    let mut me = member(ME, "Mila");
    me.role_ids = vec![40];
    let members = vec![me, member(JONAS, "Jonas"), member(ADA, "Ada")];
    party.members = table(members, |member| member.user_id);
    let (mut view, load) = page_with_reports(&sources);
    let there = opened_report(&view, &sources);
    assert!(there.actions.kick && there.actions.ban);

    // The person leaves.
    let party = data(&mut sources);
    party.members = table(vec![member(ME, "Mila")], |member| member.user_id);
    party.former.learn(&v2::FormerMember {
        user_id: JONAS,
        name: "Jonas".to_owned(),
    });
    let left = opened_report(&view, &sources);
    assert_eq!(left.name, "Jonas");
    assert_eq!(left.standing, "Not in this party any more");
    assert!(!left.actions.kick && !left.actions.ban);

    // The place of the message is not told to whoever does not see it.
    let mut hidden = wire(21, true);
    if let Some(kept) = &mut hidden.message {
        (kept.message_id, kept.channel_id) = (0, 0);
    }
    answer(&mut view, &sources, &load, loaded(vec![hidden], Vec::new()));
    let unseen = opened_report(&view, &sources);
    assert_eq!(unseen.channel.as_deref(), Some("One you cannot see"));
    assert_eq!(
        unseen.message.map(|kept| kept.now),
        Some(MessageNow::Hidden)
    );
    assert!(!unseen.actions.go_to_message && !unseen.actions.delete_message);

    let mut deleted = wire(21, true);
    if let Some(kept) = &mut deleted.message {
        kept.deleted = true;
    }
    answer(
        &mut view,
        &sources,
        &load,
        loaded(vec![deleted], Vec::new()),
    );
    let gone = opened_report(&view, &sources);
    let kept = gone.message.expect("the copy stays");
    assert_eq!(
        (kept.text.as_str(), kept.now),
        ("You idiot", MessageNow::Deleted)
    );
    assert!(!gone.actions.go_to_message && !gone.actions.delete_message);
}

#[test]
fn a_report_about_the_owner_who_reads_it_offers_no_kick() {
    let mut sources = reading();
    let party = data(&mut sources);
    party.owner_id = ME;
    party.server_permissions = Permissions::ALL;
    let (mut view, load) = page_with_reports(&sources);
    let own = v2::Report {
        user_id: ME,
        ..wire(21, false)
    };
    answer(&mut view, &sources, &load, loaded(vec![own], Vec::new()));
    let own = opened_report(&view, &sources);
    assert!(own.about_reader && !own.actions.kick && !own.actions.ban);
    assert_eq!(own.settle_hint(), "When you are done, settle the report.");
}

#[test]
fn older_reports_come_under_the_list_they_were_asked_for() {
    let sources = reading();
    let (mut view, load) = page_with_reports(&sources);
    let settled = vec![
        settled_by(wire(19, false), ADA),
        settled_by(wire(18, false), ADA),
    ];
    let done = ReportDone::Loaded {
        shown: None,
        result: Ok(LoadedReports {
            open: rows(vec![wire(21, true)], false),
            settled: rows(settled, true),
            shown: None,
        }),
    };
    answer(&mut view, &sources, &load, done);
    let older = ReportCommand::LoadOlder { settled: true };
    let none = ReportCommand::LoadOlder { settled: false };
    assert_eq!(report(&mut view, &sources, none), [], "there are no older");
    let ask = one(report(&mut view, &sources, older));
    assert_eq!(
        ask.call,
        ReportCall::Older {
            settled: true,
            before: 18
        }
    );
    assert!(page(&view, &sources).settled.loading_older);
    assert_eq!(report(&mut view, &sources, older), [], "one at a time");

    let failed = ReportDone::Older {
        settled: true,
        before: 18,
        result: Err(RequestError::TimedOut),
    };
    answer(&mut view, &sources, &ask, failed);
    let list = page(&view, &sources).settled;
    assert!(
        list.has_older && !list.loading_older,
        "it can be tried again"
    );
    assert_eq!(notices(&view).len(), 1);
    assert_eq!(notices(&view)[0].1, ToastKind::Failed);

    let ask = one(report(&mut view, &sources, older));
    let found = ReportDone::Older {
        settled: true,
        before: 18,
        result: Ok(rows(vec![settled_by(wire(12, false), ME)], false)),
    };
    answer(&mut view, &sources, &ask, found);
    let list = page(&view, &sources).settled;
    assert_eq!(ids(&list), [19, 18, 12]);
    assert!(!list.has_older);
}

#[test]
fn a_page_that_does_not_load_says_so_and_tries_again() {
    let sources = reading();
    let mut view = on_party(&sources);
    let open_page = Command::ShowPartySettings(PartySettingsPage::Reports);
    let ask = one(go(&mut view, &sources, open_page));
    assert_eq!(page(&view, &sources).state, ReportsState::Loading);
    let failed = ReportDone::Loaded {
        shown: None,
        result: Err(RequestError::TimedOut),
    };
    answer(&mut view, &sources, &ask, failed);
    assert_eq!(page(&view, &sources).state, ReportsState::Failed);
    let again = one(report(&mut view, &sources, ReportCommand::Load));
    answer(&mut view, &sources, &again, loaded(Vec::new(), Vec::new()));
    assert_eq!(page(&view, &sources).state, ReportsState::Ready);
    assert!(page(&view, &sources).is_empty());
}

#[test]
fn nothing_of_the_reports_is_kept_once_they_are_not_the_users_to_read() {
    // The permission goes.
    let mut sources = reading();
    let (mut view, _) = page_with_reports(&sources);
    data(&mut sources).server_permissions -= Permissions::MANAGE_REPORTS;
    finish_turn(&mut view, &sources);
    assert_eq!(view.admin.reports.page, None);
    assert_eq!(page(&view, &sources), Reports::default());

    // The party refuses before the mirror knows.
    let sources = reading();
    let (mut view, load) = page_with_reports(&sources);
    let refused = ReportDone::Loaded {
        shown: Some(21),
        result: Err(denied()),
    };
    answer(&mut view, &sources, &load, refused);
    let state = shown(&view, &sources);
    assert!(state.party_admin.reports.is_empty());
    assert_eq!(state.party_admin.reports.shown, None);
    assert!(state.party.access.refused(PartySettingsPage::Reports));

    // The connection is lost, the page is closed, the party is left.
    let mut sources = reading();
    let (mut view, load) = page_with_reports(&sources);
    data(&mut sources).connection = parties_core::ConnectionState::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::ZERO,
    };
    finish_turn(&mut view, &sources);
    assert_eq!(view.admin.reports.page, None);
    for command in [
        Command::ClosePartySettings,
        Command::ShowPartySettings(PartySettingsPage::Overview),
        Command::ShowView(View::Home),
    ] {
        let mut sources = reading();
        data(&mut sources).server_permissions |= Permissions::MANAGE_SERVER;
        let (mut view, _) = page_with_reports(&sources);
        go(&mut view, &sources, command.clone());
        assert_eq!(view.admin.reports.page, None, "{command:?}");
        // What was on its way finds nothing to fill.
        answer(
            &mut view,
            &sources,
            &load,
            loaded(vec![wire(21, true)], Vec::new()),
        );
        assert_eq!(view.admin.reports.page, None, "{command:?}");
    }
}

// --- One report ---

#[test]
fn settling_is_sent_once_and_moves_the_report() {
    let sources = reading();
    let (mut view, _) = page_with_reports(&sources);
    let settle_it = ReportCommand::Settle {
        report: ReportId(21),
        outcome: ReportOutcome::Dismissed,
    };
    let ask = one(report(&mut view, &sources, settle_it));
    assert!(opened_report(&view, &sources).settling);
    assert_eq!(report(&mut view, &sources, settle_it), []);

    let done = ReportDone::Settled {
        report: 21,
        outcome: ReportOutcome::Dismissed,
        result: Ok(()),
        now: None,
    };
    answer(&mut view, &sources, &ask, done);
    let listed = page(&view, &sources);
    assert_eq!(
        (ids(&listed.open), ids(&listed.settled)),
        (vec![20], vec![21])
    );
    let settled = opened_report(&view, &sources);
    assert!(!settled.settling);
    let strip = settled.settled.expect("what became of it");
    assert_eq!(strip.outcome, ReportOutcome::Dismissed);
    assert!(strip.by.starts_with("Mila, "), "{}", strip.by);
    let actions = settled.actions;
    assert!(actions.go_to_message && !actions.delete_message);
    // It cannot be taken back.
    assert_eq!(report(&mut view, &sources, settle_it), []);
}

#[test]
fn a_report_somebody_else_settled_says_who_it_was() {
    let sources = reading();
    let settle_it = ReportCommand::Settle {
        report: ReportId(21),
        outcome: ReportOutcome::Dismissed,
    };
    let conflicts = |now: Option<SettledBy>| ReportDone::Settled {
        report: 21,
        outcome: ReportOutcome::Dismissed,
        result: Err(conflict()),
        now,
    };
    let (mut view, _) = page_with_reports(&sources);
    let ask = one(report(&mut view, &sources, settle_it));
    let by_ada = SettledBy {
        report: settled_by(wire(21, true), ADA),
        name: String::new(),
    };
    answer(&mut view, &sources, &ask, conflicts(Some(by_ada)));
    // The report is settled: nothing failed.
    let by_ada = "Ada has already settled this report.";
    assert_eq!(notices(&view), [(by_ada, ToastKind::Done)]);
    let strip = opened_report(&view, &sources).settled.expect("settled");
    assert_eq!(strip.outcome, ReportOutcome::DealtWith);

    let (mut view, _) = page_with_reports(&sources);
    let ask = one(report(&mut view, &sources, settle_it));
    answer(&mut view, &sources, &ask, conflicts(None));
    let by_somebody = "This report was settled already.";
    assert_eq!(notices(&view), [(by_somebody, ToastKind::Done)]);

    // The user only looks at it, and the lists come anew.
    let (mut view, load) = page_with_reports(&sources);
    let settled = vec![settled_by(wire(21, true), ADA)];
    answer(
        &mut view,
        &sources,
        &load,
        loaded(vec![wire(20, false)], settled),
    );
    assert!(opened_report(&view, &sources).settled.is_some());
    assert_eq!(notices(&view), [(by_ada, ToastKind::Done)]);
}

#[test]
fn a_report_that_is_gone_closes_with_a_notice() {
    let sources = reading();
    let (mut view, load) = page_with_reports(&sources);
    let without = ReportDone::Loaded {
        shown: Some(21),
        result: Ok(LoadedReports {
            open: rows(vec![wire(20, false)], false),
            settled: rows(Vec::new(), false),
            shown: None,
        }),
    };
    answer(&mut view, &sources, &load, without);
    assert_eq!(page(&view, &sources).shown, None);
    assert_eq!(notices(&view), [(msg::error_gone(), ToastKind::Failed)]);
}

/// The outcome of a report that is gone, and one that the party did not take:
/// that is a failure, unlike the one somebody else was faster with.
#[test]
fn an_outcome_that_did_not_come_about_is_a_failure() {
    let sources = reading();
    let settle_it = ReportCommand::Settle {
        report: ReportId(21),
        outcome: ReportOutcome::Dismissed,
    };
    for error in [not_found(), RequestError::TimedOut] {
        let (mut view, _) = page_with_reports(&sources);
        let ask = one(report(&mut view, &sources, settle_it));
        let failed = ReportDone::Settled {
            report: 21,
            outcome: ReportOutcome::Dismissed,
            result: Err(error),
            now: None,
        };
        answer(&mut view, &sources, &ask, failed);
        let said = notices(&view);
        assert_eq!(said.len(), 1);
        assert_eq!(said[0].1, ToastKind::Failed, "{}", said[0].0);
    }
}

/// With little room the row of yesterday has no clock beside the day.
#[test]
fn a_row_says_when_the_report_was_made() {
    const DAY: i64 = 24 * 60 * 60 * 1000;
    let sources = reading();
    let (mut view, load) = page_with_reports(&sources);
    let made = |days: i64| {
        let then = u64::try_from(NOW - days * DAY).unwrap();
        wire(TimeSortableId::from_unix_ms(then, 0).unwrap().get(), true)
    };
    let open = vec![made(0), made(1), made(30)];
    answer(&mut view, &sources, &load, loaded(open, Vec::new()));
    let rows = page(&view, &sources).open.rows;
    let [today, yesterday, older] = &rows[..] else {
        panic!("three rows were expected, not {rows:?}");
    };
    let clock = text::clock(NOW);
    assert_eq!((&today.when, &today.when_short), (&clock, &clock));
    let day = "Yesterday";
    assert!(yesterday.when.starts_with("Yesterday ") && yesterday.when.contains(':'));
    assert_eq!(yesterday.when_short, day);
    let date = text::date(NOW - 30 * DAY);
    assert_eq!((&older.when, &older.when_short), (&date, &date));
}

#[test]
fn deleting_the_message_asks_first_and_leaves_the_report_open() {
    let sources = reading();
    let (mut view, _) = page_with_reports(&sources);
    let ask_first = ReportCommand::AskDeleteMessage(ReportId(21));
    assert_eq!(report(&mut view, &sources, ask_first), []);
    let Some(Prompt::Confirm(question)) = &view.prompt else {
        panic!("a question was expected, not {:?}", view.prompt);
    };
    assert_eq!(question.title, "Delete this message?");
    let ask = one(go(&mut view, &sources, Command::AcceptPrompt));
    assert_eq!(ask.call, ReportCall::DeleteMessage(QUOTED));
    let done = ReportDone::MessageDeleted {
        message: QUOTED,
        result: Ok(()),
    };
    answer(&mut view, &sources, &ask, done);
    let after = opened_report(&view, &sources);
    assert_eq!(after.settled, None);
    assert_eq!(
        after.message.map(|kept| kept.now),
        Some(MessageNow::Deleted)
    );

    // Without the right to it there is no question.
    let mut sources = reading();
    moderates(&mut sources, Permissions::VIEW_CHANNEL);
    let (mut view, _) = page_with_reports(&sources);
    assert!(!opened_report(&view, &sources).actions.delete_message);
    report(&mut view, &sources, ask_first);
    assert_eq!(view.prompt, None);
}

#[test]
fn going_to_the_message_leaves_the_page_only_once_it_is_there() {
    let sources = reading();
    let went = |result| ReportDone::WentTo {
        channel: GENERAL,
        message: QUOTED,
        opened: true,
        result,
    };
    let go_there = ReportCommand::GoToMessage(ReportId(21));
    let (mut view, _) = page_with_reports(&sources);
    let ask = one(report(&mut view, &sources, go_there));
    let there = ReportCall::GoTo {
        channel: GENERAL,
        message: QUOTED,
    };
    assert_eq!(ask.call, there);
    let gone = went(Err(ChatError::Request(not_found())));
    answer(&mut view, &sources, &ask, gone);
    assert_eq!(view.party_settings, Some(PartySettingsPage::Reports));
    assert_eq!(notices(&view).len(), 1);

    let ask = one(report(&mut view, &sources, go_there));
    answer(&mut view, &sources, &ask, went(Ok(())));
    finish_turn(&mut view, &sources);
    assert_eq!(view.party_settings, None);
    assert_eq!(view.highlighted, Some(QUOTED));
    assert_eq!(view.admin.reports.page, None);

    // A user who has left the page meanwhile is not taken from where they
    // are.
    let (mut view, _) = page_with_reports(&sources);
    let ask = one(report(&mut view, &sources, go_there));
    go(&mut view, &sources, Command::ShowView(View::Home));
    answer(&mut view, &sources, &ask, went(Ok(())));
    assert_eq!(view.view, View::Home);
}

#[test]
fn a_chat_opened_for_a_message_nobody_waits_for_is_closed() {
    const KITCHEN: u64 = GENERAL + 1;
    let mut sources = reading();
    let party = data(&mut sources);
    party.channels = table(
        vec![
            channel(GENERAL, ChannelKind::Text, "general"),
            channel(KITCHEN, ChannelKind::Text, "kitchen"),
        ],
        |channel| channel.id,
    );
    let went = |channel, opened, result| ReportDone::WentTo {
        channel,
        message: QUOTED,
        opened,
        result,
    };
    let (mut view, page) = page_with_reports(&sources);
    go(&mut view, &sources, Command::ClosePartySettings);
    let leaves = one(answer(
        &mut view,
        &sources,
        &page,
        went(KITCHEN, true, Ok(())),
    ));
    assert_eq!(leaves.call, ReportCall::LeaveChat { channel: KITCHEN });
    assert_eq!(view.selected_channel.get(&1), None, "nobody is moved");
    // Not the one on show, one that was open before, or one that the driver
    // closed itself because the message is not there.
    for stays in [
        went(GENERAL, true, Ok(())),
        went(KITCHEN, false, Ok(())),
        went(KITCHEN, true, Err(ChatError::Request(not_found()))),
    ] {
        assert_eq!(answer(&mut view, &sources, &page, stays), []);
    }
}

#[test]
fn a_report_that_is_not_opened_cannot_be_acted_on() {
    let sources = reading();
    let (mut view, _) = page_with_reports(&sources);
    report(&mut view, &sources, ReportCommand::Show(None));
    for command in [
        ReportCommand::GoToMessage(ReportId(21)),
        ReportCommand::AskDeleteMessage(ReportId(21)),
        ReportCommand::Settle {
            report: ReportId(21),
            outcome: ReportOutcome::Dismissed,
        },
    ] {
        assert_eq!(report(&mut view, &sources, command), [], "{command:?}");
        assert_eq!(view.prompt, None);
    }
    assert_eq!(
        view.admin.reports.page.as_ref().map(|page| page.session),
        Some(SessionKey(1))
    );
}
