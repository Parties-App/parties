//! Who counts as somebody a report is about, and as the owner, who reads all:
//! after a report is gone, in a local session, and when the owner changes.

use parties_perm::Permissions;
use parties_proto::limits::REPORT_RETENTION;
use parties_proto::v2::{self, ReportState, StatusCode, fetch_audit_log::Anchor};

use super::bounds::{fill, millis};
use super::common::temp::TempDatabase;
use super::common::{Client, Harness, Login, OWNER_SEED, SECOND, config};
use super::{about_member, audit_page, party, settle, settled_in_log};

fn may_read_the_log(h: &mut Harness, owner: Client, clients: &[Client]) {
    let role = h.create_role(owner, "Auditor", Permissions::VIEW_AUDIT_LOG);
    for client in clients {
        h.assign(owner, *client, role);
    }
}

#[test]
fn the_audit_log_does_not_name_a_report_once_its_time_is_over() {
    let mut p = party();
    may_read_the_log(&mut p.h, p.owner, &[p.mia, p.max]);
    p.h.ok(p.ada, about_member(p.max.user));
    let id = p.only(p.mia).id;
    p.h.ok(p.mia, settle(id, ReportState::DealtWith));
    assert_eq!(settled_in_log(&mut p.h, p.max), [0; 0]);
    assert_eq!(settled_in_log(&mut p.h, p.mia), [id]);

    p.h.advance(millis(REPORT_RETENTION));
    assert!(p.h.reports(p.owner, true).reports.is_empty(), "it is gone");
    // For whom it was about, and with that for everybody but the owner.
    assert_eq!(settled_in_log(&mut p.h, p.max), [0; 0]);
    assert_eq!(settled_in_log(&mut p.h, p.mia), [0; 0]);
    assert_eq!(settled_in_log(&mut p.h, p.owner), [id]);
}

#[test]
fn the_audit_log_does_not_name_a_report_another_took_the_place_of() {
    let file = TempDatabase::new("reports-replaced");
    let mut h = Harness::over(file.open(), config());
    let owner = h.join(OWNER_SEED, "Owner");
    let for_two = v2::CreateJoinCode {
        max_uses: 2,
        ..Default::default()
    };
    let code = h.create_code(owner, for_two).1;
    let [ada, max] = [(3, "Ada"), (4, "Max")].map(|(seed, name)| {
        h.login(seed, &Login::named(name).with_code(&code))
            .expect("admitted")
    });
    may_read_the_log(&mut h, owner, &[max]);
    h.ok(ada, about_member(max.user));
    let id = h.reports(owner, false).reports[0].id;
    h.ok(owner, settle(id, ReportState::DealtWith));
    let now = h.now;
    drop(h);
    fill(&file, now.0);

    let mut h = Harness::over(file.open(), config());
    let owner = h.join(OWNER_SEED, "Owner");
    let ada = h.join(3, "Ada");
    let max = h.join(4, "Max");
    assert_eq!(h.reports(owner, true).reports.len(), 1);
    h.ok(ada, about_member(owner.user));
    assert!(h.reports(owner, true).reports.is_empty(), "it made room");
    assert_eq!(settled_in_log(&mut h, max), [0; 0]);
    assert_eq!(settled_in_log(&mut h, owner), [id]);
}

/// Entries that are left out neither shorten a page nor end the listing.
#[test]
fn the_audit_log_goes_on_behind_entries_somebody_is_not_sent() {
    let mut p = party();
    may_read_the_log(&mut p.h, p.owner, &[p.max]);
    for _ in 0..3 {
        p.h.advance(SECOND);
        p.h.ok(p.ada, about_member(p.max.user));
        let id = p.only(p.mia).id;
        p.h.ok(p.mia, settle(id, ReportState::Dismissed));
    }
    let mut read = |client: Client, limit: u32| {
        let mut ids = Vec::new();
        let mut anchor = None;
        loop {
            let request = v2::FetchAuditLog {
                anchor,
                limit,
                ..Default::default()
            };
            let page = audit_page(&mut p.h, client, request);
            assert!(page.reached_end || page.entries.len() == limit as usize);
            ids.extend(page.entries.iter().map(|entry| entry.id));
            if page.reached_end {
                return ids;
            }
            anchor = ids.last().copied().map(Anchor::BeforeId);
        }
    };
    let whole = read(p.owner, 100);
    assert!(whole.len() > 5);
    // The three newest are the ones about himself.
    assert_eq!(read(p.max, 1), whole[3..]);
    assert_eq!(read(p.max, 2), whole[3..]);
}

#[test]
fn a_local_session_reads_the_reports_about_its_own_member() {
    let mut p = party();
    p.h.disconnect(p.max);
    let ordinary = p.h.join(4, "Max");
    p.h.assign(p.owner, ordinary, p.reader);
    p.h.ok(p.ada, about_member(p.max.user));
    assert_eq!(p.open(ordinary), 0);
    assert!(p.h.reports(ordinary, false).reports.is_empty());

    p.h.disconnect(ordinary);
    let login = Login::named("Max").at_address("127.0.0.1:50000");
    let local = p.h.login_local(4, &login).expect("the local token");
    assert_eq!(local.user, p.max.user);
    assert_eq!(p.open(local), 1);
    let id = p.only(local).id;
    p.h.ok(local, settle(id, ReportState::Dismissed));
    assert_eq!(settled_in_log(&mut p.h, local), [id]);
}

#[test]
fn a_former_owner_reads_the_reports_about_themself_no_more() {
    let mut p = party();
    p.h.assign(p.owner, p.owner, p.reader);
    p.h.ok(p.ada, about_member(p.owner.user));
    p.h.ok(p.ada, about_member(p.max.user));
    assert_eq!(p.open(p.owner), 2);
    let about_owner = p.h.reports(p.owner, false).reports[1].id;

    let (previous, outcome) = p.h.world.reset_owner("handing over", p.h.now);
    p.h.absorb(outcome);
    assert_eq!(previous, Ok(Some(p.owner.user)));
    assert_eq!(p.open(p.owner), 1, "they were told");
    assert_eq!(p.only(p.owner).user_id, p.max.user.0);
    p.h.refused(
        p.owner,
        settle(about_owner, ReportState::Dismissed),
        StatusCode::NotFound,
    );
    assert_eq!(p.open(p.mia), 2);
    let again = p.h.join(OWNER_SEED, "Owner");
    assert_eq!(p.open(again), 1, "as the snapshot says");
}
