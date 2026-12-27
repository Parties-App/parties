//! How many reports there may be, how long they stay, and how a list of them
//! is read.

use parties_proto::ids::TimeSortableId;
use parties_proto::limits::{
    MAX_OPEN_REPORTS_PER_MEMBER, MAX_REPORTS, MAX_REPORTS_PER_WINDOW, REPORT_RETENTION,
    REPORT_WINDOW,
};
use parties_proto::v2::{self, ReportState, StatusCode, client_frame::Body, response::Payload};
use parties_server::Storage;
use parties_server::storage::{MIGRATIONS, SCHEMA_VERSION};

use super::common::temp::TempDatabase;
use super::common::{Harness, Login, OWNER_SEED, SECOND, config};
use super::{about_member, about_message, party, settle};

fn millis(time: core::time::Duration) -> u64 {
    u64::try_from(time.as_millis()).expect("a short time")
}

#[test]
fn a_member_makes_a_bounded_number_of_reports() {
    let mut p = party();
    let mut messages = Vec::new();
    for index in 0..=MAX_OPEN_REPORTS_PER_MEMBER {
        // Slowly enough for the bound on messages.
        p.h.advance(2 * SECOND);
        messages.push(p.h.send(p.max, p.general, &format!("Number {index}")));
    }
    for (index, message) in messages[..MAX_OPEN_REPORTS_PER_MEMBER].iter().enumerate() {
        if index > 0 && index % MAX_REPORTS_PER_WINDOW == 0 {
            // Not `RateLimited`: that would hold back every other request
            // of the client that waits in the same lane.
            p.h.refused(p.ada, about_message(message.id), StatusCode::LimitExceeded);
            p.h.advance(millis(REPORT_WINDOW));
        }
        p.h.ok(p.ada, about_message(message.id));
    }
    p.h.advance(millis(REPORT_WINDOW));
    let last = about_message(messages[MAX_OPEN_REPORTS_PER_MEMBER].id);
    p.h.refused(p.ada, last.clone(), StatusCode::LimitExceeded);
    // The bound is of the member: another one reports, and a settled one
    // makes room.
    p.h.ok(p.mia, last.clone());
    let oldest = p.h.reports(p.owner, false).reports[1].id;
    p.h.ok(p.owner, settle(oldest, ReportState::DealtWith));
    p.h.ok(p.ada, last);
    p.h.check();
}

/// Fills the empty table of reports behind the world's back: with this many
/// requests the test would take minutes.
fn fill(file: &TempDatabase, now: u64) {
    let connection = rusqlite::Connection::open(&file.0).expect("the file");
    connection.execute_batch("BEGIN").expect("a transaction");
    let first = TimeSortableId::from_unix_ms(now - 1000, 0).expect("an id");
    for index in 0..i64::try_from(MAX_REPORTS).expect("a small number") {
        let id = i64::try_from(first.get()).expect("an id") + index;
        connection
            .execute(
                "INSERT INTO reports (id, reporter_id, user_id, reason, note) \
                 VALUES (?1, ?2, 7, 1, '')",
                [id, 1000 + index],
            )
            .expect("a report");
    }
    connection.execute_batch("COMMIT").expect("written");
}

#[test]
fn a_full_server_gives_up_settled_reports_and_refuses_when_all_are_open() {
    let file = TempDatabase::new("reports-full");
    let mut h = Harness::over(file.open(), config());
    let owner = h.join(OWNER_SEED, "Owner");
    let now = h.now;
    drop(h);
    fill(&file, now.0);

    let mut h = Harness::over(file.open(), config());
    let owner_again = h.join(OWNER_SEED, "Owner");
    assert_eq!(owner_again.user, owner.user);
    let owner = owner_again;
    let all = u32::try_from(MAX_REPORTS).expect("a small number");
    assert_eq!(h.mirror(owner).open_reports, all);
    let code = h.create_code(owner, v2::CreateJoinCode::default()).1;
    let ada = h
        .login(3, &Login::named("Ada").with_code(&code))
        .expect("admitted");
    h.refused(ada, about_member(owner.user), StatusCode::LimitExceeded);

    let settled = h.reports(owner, false).reports[3].id;
    h.ok(owner, settle(settled, ReportState::Dismissed));
    h.ok(ada, about_member(owner.user));
    assert!(h.reports(owner, true).reports.is_empty(), "it made room");
    assert_eq!(h.mirror(owner).open_reports, all);
    assert_eq!(h.reports(owner, false).reports[0].reporter_id, ada.user.0);
    h.check();
}

#[test]
fn settled_reports_go_after_their_time_and_open_ones_stay() {
    let mut p = party();
    p.h.ok(p.ada, about_member(p.max.user));
    p.h.ok(p.max, about_member(p.ada.user));
    let id = p.h.reports(p.owner, false).reports[0].id;
    p.h.ok(p.owner, settle(id, ReportState::DealtWith));
    let settled_at = p.h.now;
    // A world that sleeps until the next thing is due wakes up for it.
    let mut due = None;
    while due.is_none() {
        let next = p.h.world.next_deadline().expect("something is due");
        p.h.advance(next.0.saturating_sub(p.h.now.0).max(1));
        if p.h.reports(p.owner, true).reports.is_empty() {
            due = Some(p.h.now);
        }
    }
    let due = due.expect("it went");
    assert_eq!(due.0 - settled_at.0, millis(REPORT_RETENTION));
    p.only(p.owner);
    let h = p.h.restart();
    let connection = h.world.storage();
    assert!(connection.is_consistent().expect("checks run"));
}

#[test]
fn pages_of_reports_go_on_where_the_last_one_ended() {
    let mut p = party();
    let mut ids = Vec::new();
    for index in 0..5 {
        p.h.advance(SECOND);
        let message = p.h.send(p.max, p.general, &format!("Number {index}"));
        p.h.ok(p.ada, about_message(message.id));
        ids.insert(0, p.h.reports(p.owner, false).reports[0].id);
    }
    let mut read = Vec::new();
    let mut before = 0;
    loop {
        let request = Body::ListReports(v2::ListReports {
            before_id: before,
            limit: 2,
            settled: false,
        });
        let Payload::ListReports(page) = p.h.page(p.mia, request) else {
            panic!("not a page of reports");
        };
        assert!(page.reports.len() <= 2);
        read.extend(page.reports.iter().map(|report| report.id));
        before = *read.last().expect("a report");
        if page.reached_end {
            break;
        }
    }
    assert_eq!(read, ids);
}

#[test]
fn a_database_from_before_the_reports_opens_and_takes_them() {
    let file = TempDatabase::new("before-reports");
    let mut h = Harness::over(file.open(), config());
    h.join(OWNER_SEED, "Owner");
    let before = h.durable().clone();
    drop(h);
    let connection = rusqlite::Connection::open(&file.0).expect("the file");
    connection
        .execute_batch("DROP TABLE reports; PRAGMA user_version = 2;")
        .expect("version 2");
    drop(connection);

    let mut storage = Storage::open(&file.0).expect("the file opens");
    let pending = storage.pending_migrations().expect("pending");
    assert_eq!(pending.len(), MIGRATIONS[2..].len());
    assert_eq!(pending[0].version, 3);
    assert_eq!(storage.migrate().expect("migrates"), SCHEMA_VERSION);
    assert_eq!(storage.load().expect("loads").as_ref(), Some(&before));
    let mut h = Harness::over(storage, config());
    let owner = h.join(OWNER_SEED, "Owner");
    assert!(h.reports(owner, false).reports.is_empty());
    assert!(h.world.storage().is_consistent().expect("checks run"));
}
