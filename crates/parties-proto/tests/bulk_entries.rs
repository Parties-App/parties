//! What a client keeps of the lists within the entries of a page
//! (`docs/architecture/03-protocol-v2.md` section 7).

use parties_proto::bulk::BulkCollector;
use parties_proto::limits::{
    MAX_ATTACHMENTS_PER_MESSAGE, MAX_AUDIT_CHANGES, MAX_JOIN_CODE_USES, MAX_MENTIONS_PER_MESSAGE,
    MAX_REACTIONS_PER_MESSAGE, MAX_READY_ITEMS,
};
use parties_proto::v2::client_frame::Body;
use parties_proto::v2::response::Payload;
use parties_proto::v2::{
    Attachment, AuditChange, AuditEntry, AuditPage, ClientFrame, FetchAuditLog, FetchHistory,
    HistoryPage, JoinCode, JoinCodePage, ListJoinCodes, ListMembers, ListReports, Member,
    MemberPage, Mentions, Message, Reaction, Report, ReportPage, ReportedMessage, Response,
};

/// The page of one frame as a client keeps it.
fn kept(asked: Body, page: Payload) -> Payload {
    let request = ClientFrame {
        request_id: 1,
        body: Some(asked),
        ..ClientFrame::default()
    };
    let mut collector = BulkCollector::new(&request).expect("a bulk request");
    let frame = Response {
        request_id: 1,
        status: None,
        payload: Some(page),
    };
    collector.push(frame).expect("a page");
    let result = collector.finish().expect("a frame came");
    result.payload.expect("a page")
}

fn message(attachments: usize, reactions: usize, mentions: usize) -> Message {
    Message {
        attachments: vec![Attachment::default(); attachments],
        reactions: vec![Reaction::default(); reactions],
        mentions: Some(Mentions {
            user_ids: vec![1; mentions],
            role_ids: vec![2; mentions],
            everyone: false,
        }),
        ..Message::default()
    }
}

/// Whoever reads the entry still sees that it breaks the rule: one more than
/// allowed is left.
#[test]
fn the_lists_of_an_entry_are_cut_behind_the_first_that_is_too_much() {
    let largest = message(
        MAX_ATTACHMENTS_PER_MESSAGE,
        MAX_REACTIONS_PER_MESSAGE,
        MAX_MENTIONS_PER_MESSAGE,
    );
    let page = Payload::FetchHistory(HistoryPage {
        messages: vec![largest.clone(), message(300, 300, 300)],
        ..HistoryPage::default()
    });
    let Payload::FetchHistory(page) = kept(Body::FetchHistory(FetchHistory::default()), page)
    else {
        panic!("the history");
    };
    let too_much = message(
        MAX_ATTACHMENTS_PER_MESSAGE + 1,
        MAX_REACTIONS_PER_MESSAGE + 1,
        MAX_MENTIONS_PER_MESSAGE + 1,
    );
    assert_eq!(page.messages, [largest, too_much]);

    let entry = |changes| AuditEntry {
        changes: vec![AuditChange::default(); changes],
        ..AuditEntry::default()
    };
    let page = Payload::FetchAuditLog(AuditPage {
        entries: vec![entry(MAX_AUDIT_CHANGES), entry(300)],
        ..AuditPage::default()
    });
    let Payload::FetchAuditLog(page) = kept(Body::FetchAuditLog(FetchAuditLog::default()), page)
    else {
        panic!("the log");
    };
    let too_much = entry(MAX_AUDIT_CHANGES + 1);
    assert_eq!(page.entries, [entry(MAX_AUDIT_CHANGES), too_much]);

    let report = |attachments, mentions| Report {
        message: Some(ReportedMessage {
            attachment_names: vec![String::new(); attachments],
            mentions: message(0, 0, mentions).mentions,
            ..ReportedMessage::default()
        }),
        ..Report::default()
    };
    let page = Payload::ListReports(ReportPage {
        reports: vec![report(300, 300)],
        ..ReportPage::default()
    });
    let Payload::ListReports(page) = kept(Body::ListReports(ListReports::default()), page) else {
        panic!("the reports");
    };
    let too_much = report(
        MAX_ATTACHMENTS_PER_MESSAGE + 1,
        MAX_MENTIONS_PER_MESSAGE + 1,
    );
    assert_eq!(page.reports, [too_much]);
}

/// The ids of an entry: all roles a server can have, and everybody a join code
/// can have let in.
#[test]
fn the_ids_of_an_entry_are_cut_likewise() {
    let ids = |number: usize| vec![1_u64; number];
    let member = |roles| Member {
        role_ids: ids(roles),
        ..Member::default()
    };
    let page = Payload::ListMembers(MemberPage {
        members: vec![member(MAX_READY_ITEMS), member(30_000)],
        ..MemberPage::default()
    });
    let Payload::ListMembers(page) = kept(Body::ListMembers(ListMembers::default()), page) else {
        panic!("the members");
    };
    let too_much = member(MAX_READY_ITEMS + 1);
    assert_eq!(page.members, [member(MAX_READY_ITEMS), too_much]);

    let code = |roles, people| JoinCode {
        role_ids: ids(roles),
        redeemed_by: ids(people),
        ..JoinCode::default()
    };
    let page = Payload::ListJoinCodes(JoinCodePage {
        join_codes: vec![code(30_000, 30_000)],
        ..JoinCodePage::default()
    });
    let Payload::ListJoinCodes(page) = kept(Body::ListJoinCodes(ListJoinCodes::default()), page)
    else {
        panic!("the join codes");
    };
    let people = usize::try_from(MAX_JOIN_CODE_USES).expect("a small number");
    assert_eq!(page.join_codes, [code(MAX_READY_ITEMS + 1, people + 1)]);
}
