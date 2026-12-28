//! Reports (`docs/architecture/07-server-management.md` section 12): members
//! make them, those with `ManageReports` read and settle them, and the
//! person a report is about learns nothing of it.

#[path = "reports/bounds.rs"]
mod bounds;
mod common;
#[path = "reports/readers.rs"]
mod readers;

use common::{Client, Harness, Login, SECOND};
use parties_perm::{ChannelId, Permissions, RoleId, UserId};
use parties_proto::v2::submit_report::Subject;
use parties_proto::v2::{
    self, ReportReason, ReportState, StatusCode, client_frame::Body, event, response::Payload,
};
use parties_server::audit::{AuditAction, AuditTarget};

const NOTE: &str = "Second time today";

fn about_message(message: u64) -> Body {
    report(Subject::MessageId(message), ReportReason::Insults, NOTE)
}

fn about_member(user: UserId) -> Body {
    report(Subject::UserId(user.0), ReportReason::Spam, "")
}

fn report(subject: Subject, reason: ReportReason, note: &str) -> Body {
    Body::SubmitReport(v2::SubmitReport {
        subject: Some(subject),
        reason: reason.into(),
        note: note.to_owned(),
    })
}

fn settle(report: u64, outcome: ReportState) -> Body {
    Body::SettleReport(v2::SettleReport {
        report_id: report,
        outcome: outcome.into(),
    })
}

fn delete(message: &v2::Message) -> Body {
    Body::DeleteMessage(v2::DeleteMessage {
        message_id: message.id,
    })
}

fn audit_page(h: &mut Harness, client: Client, request: v2::FetchAuditLog) -> v2::AuditPage {
    match h.page(client, Body::FetchAuditLog(request)) {
        Payload::FetchAuditLog(page) => page,
        other => panic!("not a page of the audit log: {other:?}"),
    }
}

/// The reports whose settling the audit log tells `client` of, newest first.
fn settled_in_log(h: &mut Harness, client: Client) -> Vec<u64> {
    let request = v2::FetchAuditLog {
        action: v2::AuditAction::ReportSettled.into(),
        ..Default::default()
    };
    let entries = audit_page(h, client, request).entries;
    entries
        .into_iter()
        .map(|entry| entry.target.expect("a target").id)
        .collect()
}

/// A party with somebody who reads reports, somebody who makes them, and
/// somebody they are about.
struct Party {
    h: Harness,
    owner: Client,
    /// Holds the role "Reader", which has `ManageReports`.
    mia: Client,
    ada: Client,
    /// Holds nothing until a test gives him something.
    max: Client,
    reader: RoleId,
    general: ChannelId,
}

fn party() -> Party {
    let (mut h, owner) = Harness::open();
    let reader = h.create_role(owner, "Reader", Permissions::MANAGE_REPORTS);
    let mia = h.join(2, "Mia");
    let ada = h.join(3, "Ada");
    let max = h.join(4, "Max");
    h.assign(owner, mia, reader);
    let general = h.channel("general");
    h.check();
    Party {
        h,
        owner,
        mia,
        ada,
        max,
        reader,
        general,
    }
}

impl Party {
    fn only(&mut self, client: Client) -> v2::Report {
        let mut page = self.h.reports(client, false);
        assert_eq!(page.reports.len(), 1);
        assert!(page.reached_end);
        page.reports.remove(0)
    }

    fn open(&self, client: Client) -> u32 {
        self.h.mirror(client).open_reports
    }

    /// Takes a permission from everybody in "general".
    fn close_general(&mut self, denied: Permissions) {
        let everyone = self.h.everyone();
        let (owner, general) = (self.owner, self.general);
        self.h
            .overwrite_role(owner, general, everyone, Permissions::EMPTY, denied);
    }
}

// ----------------------------------------------------------------------
// Who may report what
// ----------------------------------------------------------------------

#[test]
fn a_member_reports_a_message_they_can_read_and_any_member() {
    let mut p = party();
    let message = p.h.send(p.max, p.general, "You idiot");
    p.h.ok(p.ada, about_message(message.id));
    p.h.advance(SECOND);
    p.h.ok(p.ada, about_member(p.max.user));
    p.h.check();

    let page = p.h.reports(p.mia, false);
    assert_eq!(page.reports.len(), 2);
    let [person, quoted] = &page.reports[..] else {
        unreachable!()
    };
    assert!(person.id > quoted.id, "the newest first");
    assert_eq!(person.message, None);
    assert_eq!(person.reason, ReportReason::Spam as i32);
    assert_eq!(
        (person.reporter_id, person.user_id),
        (p.ada.user.0, p.max.user.0)
    );
    assert_eq!(
        *quoted,
        v2::Report {
            id: quoted.id,
            reporter_id: p.ada.user.0,
            user_id: p.max.user.0,
            reason: ReportReason::Insults.into(),
            note: NOTE.to_owned(),
            message: Some(v2::ReportedMessage {
                message_id: message.id,
                channel_id: p.general.0,
                text: "You idiot".to_owned(),
                attachment_names: Vec::new(),
                mentions: Some(v2::Mentions::default()),
                deleted: false,
            }),
            state: ReportState::Open.into(),
            settled_by: 0,
            settled_at_ms: 0,
        }
    );
}

#[test]
fn a_message_somebody_cannot_read_cannot_be_reported() {
    let mut p = party();
    let message = p.h.send(p.max, p.general, "Not for Ada");
    let old = p.h.send(p.max, p.general, "Nor this");
    p.close_general(Permissions::READ_MESSAGE_HISTORY);
    let refused =
        p.h.refused(p.ada, about_message(old.id), StatusCode::PermissionDenied);
    assert_eq!(
        refused.missing_permissions,
        Permissions::READ_MESSAGE_HISTORY.bits()
    );
    // Where the channel is hidden, the message is not there at all.
    p.close_general(Permissions::VIEW_CHANNEL);
    p.h.refused(p.ada, about_message(message.id), StatusCode::NotFound);
    p.h.refused(p.ada, about_message(4242), StatusCode::NotFound);
    assert!(p.h.reports(p.owner, false).reports.is_empty());
}

#[test]
fn what_makes_no_report_is_refused() {
    let mut p = party();
    let own = p.h.send(p.ada, p.general, "My own");
    p.h.refused(p.ada, about_message(own.id), StatusCode::Invalid);
    p.h.refused(p.ada, about_member(p.ada.user), StatusCode::Invalid);
    p.h.refused(p.ada, about_member(UserId(4242)), StatusCode::NotFound);

    // What the server wrote has no author.
    let pinned = p.h.send(p.max, p.general, "Rules");
    p.h.ok(
        p.owner,
        Body::PinMessage(v2::PinMessage {
            message_id: pinned.id,
        }),
    );
    let written =
        p.h.history(p.ada, p.general)
            .into_iter()
            .find(|message| message.author_id == 0)
            .expect("the server says what was pinned");
    p.h.refused(p.ada, about_message(written.id), StatusCode::Invalid);

    let subject = Subject::UserId(p.max.user.0);
    let long = "x".repeat(501);
    let with = |reason, note: &str| v2::SubmitReport {
        subject: Some(subject),
        reason,
        note: note.to_owned(),
    };
    for request in [
        with(0, ""),
        with(99, ""),
        with(1, &long),
        with(1, "a\0b"),
        v2::SubmitReport {
            subject: None,
            ..with(1, "")
        },
    ] {
        p.h.refused(p.ada, Body::SubmitReport(request), StatusCode::Invalid);
    }
    assert!(p.h.reports(p.owner, false).reports.is_empty());
    assert_eq!(p.open(p.owner), 0);
    p.h.check();
}

// ----------------------------------------------------------------------
// What a report keeps
// ----------------------------------------------------------------------

#[test]
fn a_report_keeps_the_message_as_it_was_after_an_edit_and_a_deletion() {
    let mut p = party();
    let attachment = p.h.upload(p.max, p.general, "photo.png", 10);
    let message = p.h.send_with(
        p.max,
        v2::SendMessage {
            channel_id: p.general.0,
            text: format!("Look, <@{}>", p.mia.user.0),
            attachment_ids: vec![attachment.id],
            mentions: Some(v2::Mentions {
                user_ids: vec![p.mia.user.0],
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    p.h.ok(p.ada, about_message(message.id));
    p.h.ok(
        p.max,
        Body::EditMessage(v2::EditMessage {
            message_id: message.id,
            text: "Good morning".to_owned(),
            mentions: None,
        }),
    );
    let kept = p.only(p.mia).message.expect("a message");
    assert_eq!(kept.text, message.text);
    assert_eq!(kept.attachment_names, ["photo.png"]);
    assert_eq!(kept.mentions, message.mentions);
    assert!(!kept.deleted);

    p.h.ok(p.max, delete(&message));
    let after = p.only(p.mia).message.expect("a message");
    assert!(after.deleted);
    assert_eq!(
        v2::ReportedMessage {
            deleted: false,
            ..after
        },
        kept
    );

    // The database holds it: it is there after a restart, and after the
    // report was settled.
    let mut h = p.h.restart();
    let mia = h.join(2, "Mia");
    assert_eq!(h.mirror(mia).open_reports, 1);
    let open = h.reports(mia, false).reports.remove(0);
    h.ok(mia, settle(open.id, ReportState::DealtWith));
    let settled = h.reports(mia, true).reports.remove(0);
    assert_eq!(settled.message.expect("a message").text, message.text);
}

#[test]
fn reporting_the_same_thing_again_changes_nothing_while_the_report_is_open() {
    let mut p = party();
    let message = p.h.send(p.max, p.general, "Buy now");
    p.h.ok(p.ada, about_message(message.id));
    let mark = p.h.mark(p.mia);
    let first = p.only(p.mia);
    p.h.advance(SECOND);
    let again = report(Subject::MessageId(message.id), ReportReason::Other, "More");
    p.h.ok(p.ada, again.clone());
    assert_eq!(p.only(p.mia), first);
    assert_eq!(p.h.mirror(p.mia).kinds_since(mark), [""; 0]);

    // Once it is settled, it is another report.
    p.h.ok(p.mia, settle(first.id, ReportState::Dismissed));
    p.h.ok(p.ada, again);
    assert_ne!(p.only(p.mia).id, first.id);
    assert_eq!(p.h.reports(p.mia, true).reports.len(), 1);
}

// ----------------------------------------------------------------------
// Who reads what
// ----------------------------------------------------------------------

#[test]
fn only_a_member_with_the_permission_reads_and_settles_reports() {
    let mut p = party();
    p.h.ok(p.ada, about_member(p.owner.user));
    let id = p.only(p.mia).id;
    let list = Body::ListReports(v2::ListReports::default());
    // Neither the one who made it nor a moderator of members.
    let moderator = Permissions::KICK_MEMBERS | Permissions::MANAGE_MESSAGES;
    let role = p.h.create_role(p.owner, "Moderator", moderator);
    p.h.assign(p.owner, p.max, role);
    for client in [p.ada, p.max] {
        p.h.bulk_refused(client, list.clone(), StatusCode::PermissionDenied);
        let body = settle(id, ReportState::DealtWith);
        let refused = p.h.refused(client, body, StatusCode::PermissionDenied);
        assert_eq!(
            refused.missing_permissions,
            Permissions::MANAGE_REPORTS.bits()
        );
        assert_eq!(p.open(client), 0);
    }
    // The owner reads the one about themselves, and an administrator reads.
    assert_eq!(p.only(p.owner).id, id);
    let administrator =
        p.h.create_role(p.owner, "Administrator", Permissions::ADMINISTRATOR);
    p.h.assign(p.owner, p.max, administrator);
    assert_eq!(p.only(p.max).id, id);
    assert_eq!(p.open(p.max), 1);
    p.h.check();
}

#[test]
fn whom_a_report_is_about_does_not_learn_of_it() {
    let mut p = party();
    let administrator =
        p.h.create_role(p.owner, "Administrator", Permissions::ADMINISTRATOR);
    p.h.assign(p.owner, p.max, administrator);
    let message = p.h.send(p.max, p.general, "I may do anything");
    let mark = p.h.mark(p.max);
    p.h.ok(p.ada, about_message(message.id));
    let id = p.only(p.mia).id;

    assert!(p.h.reports(p.max, false).reports.is_empty());
    let hidden = p.h.refused(
        p.max,
        settle(id, ReportState::Dismissed),
        StatusCode::NotFound,
    );
    let absent = p.h.refused(
        p.max,
        settle(4242, ReportState::Dismissed),
        StatusCode::NotFound,
    );
    assert_eq!(hidden, absent, "as if there were none");

    p.h.ok(p.mia, settle(id, ReportState::DealtWith));
    assert!(p.h.reports(p.max, true).reports.is_empty());
    assert_eq!(p.h.mirror(p.max).kinds_since(mark), [""; 0]);
    p.h.check();

    // Nor from the audit log, which others read in full.
    assert_eq!(settled_in_log(&mut p.h, p.max), [0; 0]);
    assert_eq!(settled_in_log(&mut p.h, p.owner), [id]);

    // Somebody who joins with the number in their snapshot: neither.
    p.h.disconnect(p.max);
    p.h.ok(p.ada, about_member(p.max.user));
    let max = p.h.join(4, "Max");
    assert_eq!(p.open(max), 0);
    assert_eq!(p.open(p.mia), 1);
}

#[test]
fn a_reader_who_may_not_see_the_channel_gets_the_text_without_the_place() {
    let mut p = party();
    let message = p.h.send(p.max, p.general, "Behind closed doors");
    p.h.ok(p.ada, about_message(message.id));
    p.close_general(Permissions::VIEW_CHANNEL);
    // Whether it was deleted would say that it is still there.
    p.h.ok(p.owner, delete(&message));
    let without_place = v2::ReportedMessage {
        text: message.text.clone(),
        mentions: Some(v2::Mentions::default()),
        ..Default::default()
    };
    assert_eq!(p.only(p.mia).message, Some(without_place.clone()));
    let seen = p.only(p.owner).message.expect("a message");
    assert_eq!(
        (seen.message_id, seen.channel_id, seen.deleted),
        (message.id, p.general.0, true)
    );

    // A channel that is gone has no place either; the text stays.
    p.h.ok(
        p.owner,
        Body::DeleteChannel(v2::DeleteChannel {
            channel_id: p.general.0,
        }),
    );
    assert_eq!(p.only(p.owner).message, Some(without_place));
}

#[test]
fn the_names_in_a_report_stay_readable_after_the_membership_ended() {
    let mut p = party();
    let second = p.h.join(5, "Noa");
    p.h.assign(p.owner, second, p.reader);
    let message = p.h.send_with(
        p.max,
        v2::SendMessage {
            channel_id: p.general.0,
            text: format!("Away with <@{}>", p.mia.user.0),
            mentions: Some(v2::Mentions {
                user_ids: vec![p.mia.user.0],
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    p.h.ok(p.ada, about_message(message.id));
    let id = p.only(second).id;
    p.h.ok(second, settle(id, ReportState::DealtWith));
    for gone in [p.ada, p.max, p.mia, second] {
        p.h.ok(gone, Body::LeaveServer(v2::LeaveServer {}));
    }
    let page = p.h.reports(p.owner, true);
    let mut names: Vec<_> = page
        .former_members
        .iter()
        .map(|former| (former.user_id, former.name.as_str()))
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            (p.mia.user.0, "Mia"),
            (p.ada.user.0, "Ada"),
            (p.max.user.0, "Max"),
            (second.user.0, "Noa"),
        ]
    );
}

// ----------------------------------------------------------------------
// Settling
// ----------------------------------------------------------------------

#[test]
fn a_report_is_settled_once_and_the_audit_log_names_nobody_and_quotes_nothing() {
    let mut p = party();
    let message = p.h.send(p.max, p.general, "Gooseberry");
    p.h.ok(p.ada, about_message(message.id));
    let id = p.only(p.mia).id;
    p.h.advance(SECOND);
    for wrong in [ReportState::Unspecified, ReportState::Open] {
        p.h.refused(p.mia, settle(id, wrong), StatusCode::Invalid);
    }
    p.h.ok(p.mia, settle(id, ReportState::DealtWith));
    p.h.refused(
        p.owner,
        settle(id, ReportState::Dismissed),
        StatusCode::Conflict,
    );
    assert!(p.h.reports(p.mia, false).reports.is_empty());
    let settled = p.h.reports(p.mia, true).reports.remove(0);
    assert_eq!(
        (settled.state, settled.settled_by, settled.settled_at_ms),
        (ReportState::DealtWith as i32, p.mia.user.0, p.h.now.0)
    );

    let entry =
        p.h.world
            .storage()
            .audit_log(1)
            .expect("audit log")
            .remove(0);
    assert_eq!(entry.action, AuditAction::ReportSettled);
    assert_eq!(entry.actor, Some(p.mia.user));
    let AuditTarget::Report(target) = entry.target else {
        panic!("not a report: {:?}", entry.target);
    };
    assert_eq!(target.0, id);
    let changes = &entry.changes;
    assert_eq!(changes.len(), 1);
    assert_eq!(
        (changes[0].field.as_str(), changes[0].after.as_str()),
        ("outcome", "dealt_with")
    );
    let written = format!("{entry:?}");
    for private in ["Gooseberry", NOTE, "Ada", "Max"] {
        assert!(!written.contains(private), "{written}");
    }
    p.h.check();
}

// ----------------------------------------------------------------------
// The number of open reports
// ----------------------------------------------------------------------

#[test]
fn readers_are_told_the_number_of_open_reports_at_once_and_when_they_connect() {
    let mut p = party();
    let marks = [p.mia, p.owner, p.ada].map(|client| p.h.mark(client));
    p.h.ok(p.ada, about_member(p.max.user));
    p.h.ok(p.max, about_member(p.ada.user));
    p.h.ok(p.max, about_member(p.mia.user));
    // Mia reads all but the one about herself.
    assert_eq!((p.open(p.owner), p.open(p.mia)), (3, 2));
    let id = p.h.reports(p.mia, false).reports[0].id;
    p.h.ok(p.owner, settle(id, ReportState::Dismissed));
    assert_eq!((p.open(p.owner), p.open(p.mia)), (2, 1));
    let told = p.h.mirror(p.mia).kinds_since(marks[0]);
    assert_eq!(told, ["ReportsChanged"; 3], "not of the one about herself");
    assert_eq!(p.h.mirror(p.owner).kinds_since(marks[1]).len(), 4);
    assert_eq!(p.h.mirror(p.ada).kinds_since(marks[2]), [""; 0]);

    // The snapshot has it, for readers only.
    let again = p.h.join(2, "Mia");
    assert_eq!(p.open(again), 1);
    let ada = p.h.join(3, "Ada");
    assert_eq!(p.open(ada), 0);
    p.h.check();
}

#[test]
fn who_gains_or_loses_the_permission_is_told_the_number() {
    let mut p = party();
    p.h.ok(p.max, about_member(p.owner.user));
    assert_eq!(p.open(p.ada), 0);
    p.h.assign(p.owner, p.ada, p.reader);
    assert_eq!(p.open(p.ada), 1);
    p.h.ok(
        p.owner,
        Body::DeleteRole(v2::DeleteRole {
            role_id: p.reader.0,
        }),
    );
    assert_eq!((p.open(p.ada), p.open(p.mia)), (0, 0));
    p.h.check();
}

#[test]
fn a_client_that_does_not_name_the_feature_is_told_nothing_of_it() {
    let mut p = party();
    p.h.ok(p.ada, about_member(p.max.user));
    let login = Login {
        without_features: true,
        ..Login::named("Mia")
    };
    let old = p.h.login(2, &login).expect("a member");
    // There is one she may read, and neither the snapshot nor an event says so.
    assert_eq!(p.h.reports(old, false).reports.len(), 1);
    assert_eq!(p.open(old), 0);
    p.h.ok(p.max, about_member(p.ada.user));
    let told =
        p.h.mirror(old)
            .events
            .iter()
            .any(|event| matches!(event.body, Some(event::Body::ReportsChanged(_))));
    assert!(!told);
    assert_eq!(p.open(p.mia), 2);
}
