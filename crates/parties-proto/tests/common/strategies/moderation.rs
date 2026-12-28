//! Strategies for moderation and for reports.

use parties_proto::v2::{
    BanMember, ListReports, Report, ReportPage, ReportedMessage, ReportsChanged, SetNickname,
    SettleReport, SubmitReport, TimeoutMember, client_frame, event, response, submit_report,
};
use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;
use proptest::strategy::Union;

use super::{enumeration, former_members, id, mentions, text};

/// What a moderator or somebody who reports asks.
pub fn moderation_request() -> BoxedStrategy<client_frame::Body> {
    let ban = (id(), any::<u32>())
        .prop_map(|(user_id, duration_seconds)| {
            client_frame::Body::BanMember(BanMember {
                user_id,
                duration_seconds,
            })
        })
        .boxed();
    let timeout = (id(), any::<u32>())
        .prop_map(|(user_id, duration_seconds)| {
            client_frame::Body::TimeoutMember(TimeoutMember {
                user_id,
                duration_seconds,
            })
        })
        .boxed();
    let nickname = (id(), text(32))
        .prop_map(|(user_id, nickname)| {
            client_frame::Body::SetNickname(SetNickname { user_id, nickname })
        })
        .boxed();
    let subject = option::of(prop_oneof![
        id().prop_map(submit_report::Subject::MessageId),
        id().prop_map(submit_report::Subject::UserId),
    ]);
    let report = (subject, enumeration(), text(200))
        .prop_map(|(subject, reason, note)| {
            client_frame::Body::SubmitReport(SubmitReport {
                subject,
                reason,
                note,
            })
        })
        .boxed();
    let settle = (id(), enumeration())
        .prop_map(|(report_id, outcome)| {
            client_frame::Body::SettleReport(SettleReport { report_id, outcome })
        })
        .boxed();
    Union::new([ban, timeout, nickname, report, settle]).boxed()
}

/// A request for a page of reports.
pub fn list_reports() -> BoxedStrategy<client_frame::Body> {
    (id(), any::<u32>(), any::<bool>())
        .prop_map(|(before_id, limit, settled)| {
            client_frame::Body::ListReports(ListReports {
                before_id,
                limit,
                settled,
            })
        })
        .boxed()
}

/// The event that says how many reports are open.
pub fn reports_changed() -> BoxedStrategy<event::Body> {
    any::<u32>()
        .prop_map(|open| event::Body::ReportsChanged(ReportsChanged { open }))
        .boxed()
}

fn report() -> BoxedStrategy<Report> {
    let message = (
        id(),
        id(),
        text(200),
        vec(text(40), 0..4),
        option::of(mentions()),
        any::<bool>(),
    )
        .prop_map(
            |(message_id, channel_id, text, attachment_names, mentions, deleted)| ReportedMessage {
                message_id,
                channel_id,
                text,
                attachment_names,
                mentions,
                deleted,
            },
        );
    (
        (id(), id(), id(), id()),
        (enumeration(), enumeration(), text(200), any::<u64>()),
        option::of(message),
    )
        .prop_map(
            |(
                (id, reporter_id, user_id, settled_by),
                (reason, state, note, settled_at_ms),
                message,
            )| Report {
                id,
                reporter_id,
                user_id,
                reason,
                note,
                message,
                state,
                settled_by,
                settled_at_ms,
            },
        )
        .boxed()
}

/// A page of reports.
pub fn report_page() -> BoxedStrategy<response::Payload> {
    (vec(report(), 0..8), any::<bool>(), former_members())
        .prop_map(|(reports, reached_end, former_members)| {
            response::Payload::ListReports(ReportPage {
                reports,
                reached_end,
                former_members,
            })
        })
        .boxed()
}
