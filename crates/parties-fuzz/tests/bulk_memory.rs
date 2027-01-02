//! What a client holds of the pages of a server that fills every entry with as
//! much as its frame carries (`docs/architecture/03-protocol-v2.md` section 7).

use parties_fuzz::alloc::{Counting, measured};
use parties_proto::bulk::{BulkCollector, BulkError};
use parties_proto::limits::{
    AUDIT_PAGE, HISTORY_PAGE, JOIN_CODE_PAGE, MAX_BULK_FRAME_LEN, MAX_PLUGINS, MEMBER_PAGE,
    REPORT_PAGE,
};
use parties_proto::prost::Message as _;
use parties_proto::v2::client_frame::Body;
use parties_proto::v2::plugin_entry::Kind;
use parties_proto::v2::response::Payload;
use parties_proto::v2::{self, ClientFrame, Response};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const MIB: usize = 1024 * 1024;

/// Collects frames as they come off the wire, one like the other, and gives the
/// most that was held at once.
fn held(body: Body, frames: u32, payload: Payload) -> (Result<Response, BulkError>, usize) {
    let request = ClientFrame {
        request_id: 1,
        body: Some(body),
        ..ClientFrame::default()
    };
    let frame = Response {
        request_id: 1,
        status: None,
        payload: Some(payload),
    };
    let frame = frame.encode_to_vec();
    assert!((MAX_BULK_FRAME_LEN / 2..=MAX_BULK_FRAME_LEN).contains(&frame.len()));
    measured(|| {
        let mut collector = BulkCollector::new(&request)?;
        for _ in 0..frames {
            collector.push(Response::decode(&frame[..]).expect("a response"))?;
        }
        collector.finish()
    })
}

fn mentions() -> Option<v2::Mentions> {
    Some(v2::Mentions {
        user_ids: vec![1; 10_000],
        role_ids: vec![1; 10_000],
        everyone: false,
    })
}

#[test]
fn a_page_of_entries_full_of_nothing_stays_small() {
    let message = v2::Message {
        attachments: vec![v2::Attachment::default(); 10_000],
        reactions: vec![v2::Reaction::default(); 10_000],
        mentions: mentions(),
        ..v2::Message::default()
    };
    let history = Payload::FetchHistory(v2::HistoryPage {
        messages: vec![message],
        ..v2::HistoryPage::default()
    });
    let entry = v2::AuditEntry {
        changes: vec![v2::AuditChange::default(); 30_000],
        ..v2::AuditEntry::default()
    };
    let audit = Payload::FetchAuditLog(v2::AuditPage {
        entries: vec![entry],
        ..v2::AuditPage::default()
    });
    let message = v2::ReportedMessage {
        attachment_names: vec![String::new(); 20_000],
        mentions: mentions(),
        ..v2::ReportedMessage::default()
    };
    let report = v2::Report {
        message: Some(message),
        ..v2::Report::default()
    };
    let reports = Payload::ListReports(v2::ReportPage {
        reports: vec![report],
        ..v2::ReportPage::default()
    });
    let member = v2::Member {
        role_ids: vec![1; 60_000],
        ..v2::Member::default()
    };
    let members = Payload::ListMembers(v2::MemberPage {
        members: vec![member],
        ..v2::MemberPage::default()
    });
    let join_code = v2::JoinCode {
        role_ids: vec![1; 30_000],
        redeemed_by: vec![1; 30_000],
        ..v2::JoinCode::default()
    };
    let join_codes = Payload::ListJoinCodes(v2::JoinCodePage {
        join_codes: vec![join_code],
        ..v2::JoinCodePage::default()
    });

    let most = u32::MAX;
    let pages = [
        (
            Body::FetchHistory(v2::FetchHistory {
                limit: most,
                ..v2::FetchHistory::default()
            }),
            HISTORY_PAGE.max,
            history,
            8 * MIB,
        ),
        (
            Body::FetchAuditLog(v2::FetchAuditLog {
                limit: most,
                ..v2::FetchAuditLog::default()
            }),
            AUDIT_PAGE.max,
            audit,
            8 * MIB,
        ),
        (
            Body::ListReports(v2::ListReports {
                limit: most,
                ..v2::ListReports::default()
            }),
            REPORT_PAGE.max,
            reports,
            8 * MIB,
        ),
        (
            Body::ListMembers(v2::ListMembers {
                limit: most,
                ..v2::ListMembers::default()
            }),
            MEMBER_PAGE.max,
            members,
            32 * MIB,
        ),
        (
            Body::ListJoinCodes(v2::ListJoinCodes {
                limit: most,
                ..v2::ListJoinCodes::default()
            }),
            JOIN_CODE_PAGE.max,
            join_codes,
            16 * MIB,
        ),
    ];
    for (body, frames, page, bound) in pages {
        let kind = format!("{:?}", parties_proto::request::RequestKind::of(&body));
        let (result, peak) = held(body, frames, page);
        assert!(result.is_ok(), "{kind}: {result:?}");
        assert!(peak > 0, "nothing is measured");
        assert!(peak <= bound, "{kind}: {peak} bytes are held at once");
    }
}

/// As many plugins as there may be, and each breaks its rule with a setting.
#[test]
fn a_list_of_plugins_full_of_nothing_stays_small() {
    let plugin = v2::PluginInfo {
        id: "org.example.quiz".to_owned(),
        ..v2::PluginInfo::default()
    };
    let setting = v2::PluginSetting {
        key: "level".to_owned(),
        choices: vec![v2::PluginChoice::default(); 30_000],
        ..v2::PluginSetting::default()
    };
    let entries = [Kind::Plugin(plugin), Kind::Setting(setting)];
    let page = v2::PluginPage {
        entries: entries
            .map(|kind| v2::PluginEntry { kind: Some(kind) })
            .to_vec(),
        ..v2::PluginPage::default()
    };
    let asked = Body::ListPlugins(v2::ListPlugins::default());
    let plugins = u32::try_from(MAX_PLUGINS).expect("a small number");
    let (result, peak) = held(asked, plugins, Payload::ListPlugins(page));
    assert!(result.is_ok(), "{result:?}");
    assert!(peak <= 8 * MIB, "{peak} bytes are held at once");
}
