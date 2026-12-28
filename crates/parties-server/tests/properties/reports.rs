//! The requests about reports, as the generator draws them.

use parties_proto::v2::{self, client_frame::Body, response::Payload, submit_report::Subject};
use proptest::prelude::*;

use super::common::{Client, Harness};
use super::pick;

/// A request about reports.
#[derive(Clone, Debug)]
pub enum ReportRequest {
    Message { message: u8, reason: i32 },
    Member { member: u8, reason: i32 },
    Settle { pick: u8, outcome: i32 },
    List { settled: bool, limit: u8 },
}

pub fn requests() -> impl Strategy<Value = ReportRequest> {
    prop_oneof![
        3 => (any::<u8>(), 0..5).prop_map(|(message, reason)| ReportRequest::Message { message, reason }),
        2 => (any::<u8>(), 1..5).prop_map(|(member, reason)| ReportRequest::Member { member, reason }),
        3 => (any::<u8>(), 1..4).prop_map(|(pick, outcome)| ReportRequest::Settle { pick, outcome }),
        1 => (any::<bool>(), any::<u8>()).prop_map(|(settled, limit)| ReportRequest::List { settled, limit }),
    ]
}

impl ReportRequest {
    /// The request as `client` makes it, with the message or the member the
    /// caller picked for it.
    pub fn body(&self, h: &mut Harness, client: Client, subject: Option<Subject>) -> Body {
        match *self {
            Self::Message { reason, .. } | Self::Member { reason, .. } => {
                Body::SubmitReport(v2::SubmitReport {
                    subject,
                    reason,
                    note: "look at this".to_owned(),
                })
            }
            Self::Settle { pick, outcome } => Body::SettleReport(v2::SettleReport {
                report_id: a_report(h, client, pick),
                outcome,
            }),
            Self::List { settled, limit } => Body::ListReports(v2::ListReports {
                settled,
                limit: limit.into(),
                before_id: 0,
            }),
        }
    }
}

/// An open report when the client may read one, now and then a settled one,
/// and otherwise none that exists.
fn a_report(h: &mut Harness, client: Client, index: u8) -> u64 {
    let settled = index.is_multiple_of(5);
    let body = Body::ListReports(v2::ListReports {
        settled,
        ..Default::default()
    });
    let Some(Payload::ListReports(page)) = h.bulk(client, body).payload else {
        return 4242;
    };
    let ids: Vec<u64> = page.reports.iter().map(|report| report.id).collect();
    pick(&ids, index).unwrap_or(4242)
}
