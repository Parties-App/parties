//! What is on its way to the party, what becomes of it when nobody asks, and
//! how much of the answers is held.

use super::*;
use crate::live::limits::{MAX_PAGE_ROWS, MAX_REPORT_PAGE_PEOPLE};

/// The queue of the driver had no room for `ask`.
fn dropped(view: &mut ViewState, ask: &ReportAsk) {
    view.not_asked(&[Effect::Reports(Box::new(ask.clone()))]);
}

/// The dialog could not even be closed.
#[test]
fn a_report_the_queue_had_no_room_for_can_be_sent_again() {
    let sources = reading();
    let mut view = on_party(&sources);
    ready_dialog(&mut view, &sources);
    let ask = one(go(&mut view, &sources, Command::AcceptPrompt));
    assert!(dialog(&view).sending);
    dropped(&mut view, &ask);
    let refused = dialog(&view);
    assert!(refused.can_send());
    assert_eq!(
        refused.refused.as_deref(),
        Some("Too much is going on. Try again in a moment.")
    );
    let again = one(go(&mut view, &sources, Command::AcceptPrompt));
    assert_eq!(again.call, ask.call);
    dropped(&mut view, &again);
    go(&mut view, &sources, Command::CancelPrompt);
    assert_eq!(view.prompt, None);

    // The dialog that is open by then is another.
    ready_dialog(&mut view, &sources);
    go(&mut view, &sources, Command::AcceptPrompt);
    dropped(&mut view, &ask);
    assert!(dialog(&view).sending);
}

#[test]
fn a_page_the_queue_had_no_room_for_can_be_loaded_again() {
    let sources = reading();
    let mut view = on_party(&sources);
    let open_page = Command::ShowPartySettings(PartySettingsPage::Reports);
    let ask = one(go(&mut view, &sources, open_page));
    dropped(&mut view, &ask);
    assert_eq!(page(&view, &sources).state, ReportsState::Failed);
    assert_eq!(finish_turn(&mut view, &sources), [], "not in a loop");
    let again = one(report(&mut view, &sources, ReportCommand::Load));
    answer(&mut view, &sources, &again, loaded(Vec::new(), Vec::new()));
    assert_eq!(page(&view, &sources).state, ReportsState::Ready);
}

#[test]
fn a_loaded_page_stays_when_the_queue_has_no_room_for_the_next() {
    let mut sources = reading();
    let (mut view, _) = page_with_reports(&sources);
    data(&mut sources).reports.open = 3;
    let again = one(finish_turn(&mut view, &sources));
    dropped(&mut view, &again);
    let listed = page(&view, &sources);
    assert_eq!(
        (listed.state, ids(&listed.open)),
        (ReportsState::Ready, vec![21, 20])
    );
    // The next change is asked about.
    data(&mut sources).reports.open = 4;
    one(finish_turn(&mut view, &sources));
}

#[test]
fn older_reports_and_an_outcome_the_queue_had_no_room_for_can_be_asked_again() {
    let sources = reading();
    let (mut view, load) = page_with_reports(&sources);
    let done = ReportDone::Loaded {
        shown: None,
        result: Ok(LoadedReports {
            open: rows(vec![wire(21, true)], true),
            ..LoadedReports::default()
        }),
    };
    answer(&mut view, &sources, &load, done);
    let settle_it = ReportCommand::Settle {
        report: ReportId(21),
        outcome: ReportOutcome::Dismissed,
    };
    for command in [ReportCommand::LoadOlder { settled: false }, settle_it] {
        let ask = one(report(&mut view, &sources, command));
        assert_eq!(report(&mut view, &sources, command), [], "one at a time");
        dropped(&mut view, &ask);
        let again = one(report(&mut view, &sources, command));
        assert_eq!(again.call, ask.call);
    }
}

/// The old lists stay under a way to ask again, which nothing else does
/// until the number changes.
#[test]
fn a_page_that_could_not_be_loaded_again_is_old_until_it_is() {
    let mut sources = reading();
    let (mut view, _) = page_with_reports(&sources);
    assert!(!page(&view, &sources).stale);
    data(&mut sources).reports.open = 3;
    let ask = one(finish_turn(&mut view, &sources));
    assert!(page(&view, &sources).loading);
    let failed = ReportDone::Loaded {
        shown: Some(21),
        result: Err(RequestError::TimedOut),
    };
    answer(&mut view, &sources, &ask, failed);
    assert_eq!(finish_turn(&mut view, &sources), [], "not in a loop");
    let old = page(&view, &sources);
    assert!(old.stale && !old.loading);

    // Trying again keeps the lists and the opened report where they are,
    // whether it gets as far as the party or not.
    let again = one(report(&mut view, &sources, ReportCommand::Load));
    let waits = page(&view, &sources);
    assert_eq!(waits.state, ReportsState::Ready);
    assert!(waits.stale && waits.loading && waits.shows(ReportId(21)));
    assert_eq!(report(&mut view, &sources, ReportCommand::Load), []);
    dropped(&mut view, &again);
    assert!(page(&view, &sources).stale);
    let again = one(report(&mut view, &sources, ReportCommand::Load));
    let open = vec![wire(22, false), wire(21, true), wire(20, false)];
    answer(&mut view, &sources, &again, loaded(open, Vec::new()));
    let now = page(&view, &sources);
    assert!(!now.stale && !now.loading);
    assert_eq!(ids(&now.open), [22, 21, 20]);
}

/// Every "Load older" brings people of its own.
#[test]
fn the_page_holds_no_more_people_than_its_bound() {
    let mut sources = reading();
    data(&mut sources).members_partial = true;
    let (mut view, load) = page_with_reports(&sources);
    let done = ReportDone::Loaded {
        shown: None,
        result: Ok(LoadedReports {
            open: rows(vec![wire(5000, false)], true),
            ..LoadedReports::default()
        }),
    };
    answer(&mut view, &sources, &load, done);
    let mut users = 1000..;
    for before in [5000, 4999, 4998, 4997, 4996] {
        let older = ReportCommand::LoadOlder { settled: false };
        let ask = one(report(&mut view, &sources, older));
        let mut found = rows(vec![wire(before - 1, false)], true);
        let people = users.by_ref().take(1000);
        found.people = people.map(|user| member(user, "Somebody")).collect();
        let done = ReportDone::Older {
            settled: false,
            before,
            result: Ok(found),
        };
        answer(&mut view, &sources, &ask, done);
    }
    let people = &view.admin.reports.page.as_ref().expect("the page").people;
    assert_eq!(people.len(), MAX_REPORT_PAGE_PEOPLE);
    // Those who came first stay.
    assert_eq!(people.keys().next(), Some(&1000));
}

/// Settled and reported anew while the lists are on their way: what comes
/// has the number that was asked for, and is from before both.
#[test]
fn a_number_that_was_another_meanwhile_has_the_lists_loaded_once_more() {
    let mut sources = reading();
    let (mut view, _) = page_with_reports(&sources);
    data(&mut sources).reports.open = 3;
    let ask = one(finish_turn(&mut view, &sources));
    for open in [2, 3] {
        data(&mut sources).reports.open = open;
        assert_eq!(finish_turn(&mut view, &sources), [], "one at a time");
    }
    let open = || vec![wire(22, false), wire(21, true), wire(20, false)];
    answer(&mut view, &sources, &ask, loaded(open(), Vec::new()));
    let again = one(finish_turn(&mut view, &sources));
    answer(&mut view, &sources, &again, loaded(open(), Vec::new()));
    assert_eq!(finish_turn(&mut view, &sources), [], "once");
}

#[test]
fn a_full_list_takes_no_older_reports() {
    let sources = reading();
    let (mut view, load) = page_with_reports(&sources);
    let most = u64::try_from(MAX_PAGE_ROWS).expect("a small number");
    // All but two of a full list, down to the report 100.
    let newest: Vec<v2::Report> = (100..98 + most).rev().map(|id| wire(id, false)).collect();
    let done = ReportDone::Loaded {
        shown: None,
        result: Ok(LoadedReports {
            open: rows(newest, true),
            ..LoadedReports::default()
        }),
    };
    answer(&mut view, &sources, &load, done);
    let older = ReportCommand::LoadOlder { settled: false };
    let ask = one(report(&mut view, &sources, older));
    let found = ReportDone::Older {
        settled: false,
        before: 100,
        result: Ok(rows(
            (90..100).rev().map(|id| wire(id, false)).collect(),
            true,
        )),
    };
    answer(&mut view, &sources, &ask, found);
    let list = page(&view, &sources).open;
    assert_eq!(list.rows.len(), MAX_PAGE_ROWS);
    assert_eq!(list.rows.last().map(|row| row.id), Some(ReportId(98)));
    assert!(!list.has_older);
    assert_eq!(report(&mut view, &sources, older), []);
}

/// Of a large party the session mirrors a part of the members only.
#[test]
fn the_kept_text_names_whom_it_mentions() {
    const NADIA: u64 = 70;
    const GONE: u64 = 71;
    let mut sources = reading();
    data(&mut sources).members_partial = true;
    let (mut view, load) = page_with_reports(&sources);
    let mut quoted = wire(21, true);
    let kept = quoted.message.as_mut().expect("a message");
    kept.text = format!("<@{ADA}> and <@{NADIA}>, ask <@{GONE}> or <@72>");
    kept.mentions = Some(v2::Mentions {
        user_ids: vec![ADA, NADIA, GONE],
        ..v2::Mentions::default()
    });
    let mut open = rows(vec![quoted], false);
    open.people = vec![member(NADIA, "Nadia")];
    let done = ReportDone::Loaded {
        shown: None,
        result: Ok(LoadedReports {
            open,
            ..LoadedReports::default()
        }),
    };
    answer(&mut view, &sources, &load, done);
    // What only looks like a mention stays as it was written.
    let named = "@Ada and @Nadia, ask @Unknown member or <@72>";
    let kept = opened_report(&view, &sources).message.expect("the copy");
    assert_eq!(kept.text, named);
    assert_eq!(page(&view, &sources).open.rows[0].excerpt, named);
}

#[test]
fn a_page_that_is_come_back_to_asks_for_as_much_as_it_had() {
    let mut sources = reading();
    let open_page = || Command::ShowPartySettings(PartySettingsPage::Reports);
    let load = |open, settled| ReportCall::Load {
        open,
        settled,
        shown: None,
    };
    let mut view = on_party(&sources);
    let first = one(go(&mut view, &sources, open_page()));
    assert_eq!(first.call, load(0, 0));
    let settled = vec![settled_by(wire(19, false), ADA)];
    let open = (20..60).rev().map(|id| wire(id, false)).collect();
    answer(&mut view, &sources, &first, loaded(open, settled));

    // Left again before the answer it still asks for as much.
    for _ in 0..2 {
        go(&mut view, &sources, Command::ClosePartySettings);
        let back = one(go(&mut view, &sources, open_page()));
        assert_eq!(back.call, load(40, 1));
        assert!(page(&view, &sources).is_empty(), "nothing else is kept");
    }
    // Nor does one that could not be loaded forget it, or a lost connection.
    let connected = data(&mut sources).connection.clone();
    data(&mut sources).connection = parties_core::ConnectionState::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::ZERO,
    };
    assert_eq!(finish_turn(&mut view, &sources), []);
    data(&mut sources).connection = connected;
    let back = one(finish_turn(&mut view, &sources));
    assert_eq!(back.call, load(40, 1));
    let failed = ReportDone::Loaded {
        shown: None,
        result: Err(RequestError::TimedOut),
    };
    answer(&mut view, &sources, &back, failed);
    let again = one(report(&mut view, &sources, ReportCommand::Load));
    assert_eq!(again.call, load(40, 1));
    // From then on it is what the page has.
    let open = vec![wire(60, false)];
    answer(&mut view, &sources, &again, loaded(open, Vec::new()));
    let again = one(report(&mut view, &sources, ReportCommand::Load));
    assert_eq!(again.call, load(1, 0));
}
