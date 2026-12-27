//! Reports: members make them, those with `ManageReports` read and settle
//! them (`docs/architecture/07-server-management.md` section 12).
//!
//! | Request | What it does |
//! |---|---|
//! | `SubmitReport` | Keeps a report of a message, with a copy of what it says, or of a member |
//! | `ListReports` | The open or the settled reports, newest first |
//! | `SettleReport` | Records what became of a report, with an audit entry |
//!
//! Who may see which report and how many there may be is decided by
//! [`crate::reports`]. The member a report is about is told nothing: no
//! event, no number and no audit entry they can read says that it exists,
//! unless they own the server. Somebody who left and joined again is another
//! member, and what is said here of their former self does not hold for them.

use std::collections::BTreeMap;

use parties_perm::{ChannelId, Permissions, UserId};
use parties_proto::ids::SessionId;
use parties_proto::limits::REPORT_PAGE;
use parties_proto::names::MAX_FORMER_MEMBERS_PER_PAGE;
use parties_proto::text;
use parties_proto::v2::{self, event, response::Payload, submit_report};
use parties_proto::version::FEATURE_REPORTS;

use super::World;
use super::access::{Authorized, Perm, Reject, Reply, field};
use super::bulk::{named, page_len};
use super::view::wire_mentions;
use crate::audit::{AuditAction, AuditChanges, AuditTarget};
use crate::ids::ReportId;
use crate::model::MemberState;
use crate::reports::{Admission, Reader, ReportEntry, ReportRefusal, Subject};
use crate::storage::{ReportedMessage, Settlement, StoredReport};

impl From<ReportRefusal> for Reject {
    fn from(refusal: ReportRefusal) -> Self {
        Self::limit(match refusal {
            ReportRefusal::TooManyAtOnce => "too many reports in a short time",
            ReportRefusal::TooManyOpen => "too many of the member's reports are open",
            ReportRefusal::Full => "the server holds as many open reports as it may",
        })
    }
}

fn reason_of(number: i32) -> Result<v2::ReportReason, Reject> {
    v2::ReportReason::try_from(number)
        .ok()
        .filter(|reason| *reason != v2::ReportReason::Unspecified)
        .ok_or_else(|| Reject::invalid("reason: not a reason of the list"))
}

fn outcome_of(number: i32) -> Result<v2::ReportState, Reject> {
    match v2::ReportState::try_from(number) {
        Ok(outcome @ (v2::ReportState::DealtWith | v2::ReportState::Dismissed)) => Ok(outcome),
        _ => Err(Reject::invalid("outcome: dealt with, or nothing to do")),
    }
}

/// An outcome as the audit log names it.
const fn outcome_name(outcome: v2::ReportState) -> &'static str {
    match outcome {
        v2::ReportState::DealtWith => "dealt_with",
        v2::ReportState::Dismissed => "dismissed",
        v2::ReportState::Open | v2::ReportState::Unspecified => "",
    }
}

/// A report as a reader is sent it. `sees` says whether the reader may see
/// the channel of the message; without it the text stays and the place goes.
fn wire_report(report: StoredReport, sees: impl Fn(ChannelId) -> bool) -> v2::Report {
    let deleted = report.message_deleted;
    v2::Report {
        id: report.id.0,
        reporter_id: report.reporter.0,
        user_id: report.reported.0,
        reason: report.reason.into(),
        note: report.note,
        message: report.message.map(|message| {
            let seen = sees(message.channel);
            v2::ReportedMessage {
                message_id: if seen { message.id.0 } else { 0 },
                channel_id: if seen { message.channel.0 } else { 0 },
                mentions: Some(wire_mentions(&message.mentions)),
                text: message.text,
                attachment_names: message.attachment_names,
                deleted: seen && deleted,
            }
        }),
        state: report
            .settled
            .map_or(v2::ReportState::Open, |settled| settled.outcome)
            .into(),
        settled_by: report.settled.map_or(0, |settled| settled.by.0),
        settled_at_ms: report.settled.map_or(0, |settled| settled.at.0),
    }
}

/// The number of open reports a new session is told; `None` for a client that
/// does not name the feature, which is never told.
pub(super) fn told_at_sign_in(ready: &v2::Ready, features: &[String]) -> Option<u32> {
    features
        .iter()
        .any(|feature| feature == FEATURE_REPORTS)
        .then_some(ready.open_reports)
}

impl Perm<'_> {
    /// As whom this member reads reports.
    fn report_reader(&self) -> Reader {
        let user = self.member().user_id;
        if self.server().owner_id == user {
            Reader::Owner
        } else {
            Reader::Member(user)
        }
    }
}

impl World {
    /// As whom the member who made a request reads reports.
    fn report_reader(&self, auth: &Authorized) -> Reader {
        self.perm(auth.user())
            .map_or(Reader::Member(auth.user()), |perm| perm.report_reader())
    }

    /// `SubmitReport`.
    pub(super) fn submit_report(
        &mut self,
        auth: &Authorized,
        request: &v2::SubmitReport,
    ) -> Result<Reply, Reject> {
        let reason = reason_of(request.reason)?;
        let note = field("note", text::report_note(&request.note))?;
        let subject = self.subject_of(auth, request)?;
        if subject.user == auth.user() {
            return Err(Reject::invalid("nobody reports themselves"));
        }
        let replaces = match self.reports.admit(auth.user(), subject, self.now)? {
            Admission::Known => return Ok(Reply::Empty),
            Admission::New { replaces } => replaces,
        };
        let message = match subject.message {
            None => None,
            Some(id) => {
                let message = self
                    .read(|storage| storage.message(id, None))?
                    .ok_or_else(Reject::not_found)?;
                Some(ReportedMessage {
                    id,
                    channel: message.channel,
                    text: message.text,
                    attachment_names: message
                        .attachments
                        .into_iter()
                        .map(|attachment| attachment.name)
                        .collect(),
                    mentions: message.mentions,
                })
            }
        };
        let report = StoredReport {
            id: ReportId(self.next_id()),
            reporter: auth.user(),
            reported: subject.user,
            reason,
            note,
            message,
            settled: None,
            message_deleted: false,
        };
        self.persist(|tx| {
            if let Some(old) = replaces {
                tx.delete_report(old)?;
            }
            tx.add_report(&report)
        })?;
        if let Some(old) = replaces {
            self.reports.remove(old);
        }
        let entry = ReportEntry {
            reporter: report.reporter,
            subject,
            settled_at: None,
        };
        self.reports.insert(report.id, entry);
        self.reports_changed = true;
        Ok(Reply::Empty)
    }

    /// Whom and what a new report is about.
    fn subject_of(&self, auth: &Authorized, request: &v2::SubmitReport) -> Result<Subject, Reject> {
        match request.subject {
            Some(submit_report::Subject::MessageId(_)) => {
                let head = auth.message().ok_or_else(Reject::not_found)?;
                let user = head
                    .author
                    .ok_or_else(|| Reject::invalid("message_id: the server wrote this message"))?;
                Ok(Subject {
                    user,
                    message: Some(head.id),
                })
            }
            Some(submit_report::Subject::UserId(id)) => {
                let user = UserId(id);
                if !self.d.members.contains_key(&user) {
                    return Err(Reject::not_found());
                }
                Ok(Subject {
                    user,
                    message: None,
                })
            }
            None => Err(Reject::invalid("subject: a message or a member")),
        }
    }

    /// `SettleReport`.
    pub(super) fn settle_report(
        &mut self,
        auth: &Authorized,
        request: v2::SettleReport,
        reason: &str,
    ) -> Result<Reply, Reject> {
        let outcome = outcome_of(request.outcome)?;
        let id = ReportId(request.report_id);
        let entry = self
            .reports
            .get(id, self.report_reader(auth))
            .ok_or_else(Reject::not_found)?;
        if entry.settled_at.is_some() {
            return Err(Reject::conflict("the report was settled already"));
        }
        let mut changes = AuditChanges::new();
        changes.set("outcome", outcome_name(outcome));
        let target = AuditTarget::Report(id);
        let entry = self.audit_by(auth, AuditAction::ReportSettled, target, changes, reason);
        let settlement = Settlement {
            outcome,
            by: auth.user(),
            at: self.now,
        };
        self.persist(|tx| {
            tx.settle_report(id, settlement)?;
            tx.audit(&entry)
        })?;
        self.reports.settle(id, settlement.at);
        self.reports_changed = true;
        // The time it is kept for begins.
        self.deadline = None;
        Ok(Reply::Empty)
    }

    /// `ListReports`.
    pub(super) fn list_reports(
        &mut self,
        auth: &Authorized,
        request: v2::ListReports,
    ) -> Result<Payload, Reject> {
        let (ids, reached_end) = self.reports.page(
            self.report_reader(auth),
            request.settled,
            named(request.before_id, ReportId),
            page_len(REPORT_PAGE, request.limit),
        );
        let stored = self.read(|storage| storage.reports(&ids))?;
        let perm = self.perm(auth.user());
        let sees = |channel: ChannelId| {
            perm.as_ref()
                .zip(self.d.channels.get(&channel))
                .is_some_and(|(perm, channel)| {
                    let held = perm.in_channel(channel, self.now);
                    held.contains(Permissions::VIEW_CHANNEL)
                })
        };
        let reports: Vec<v2::Report> = stored
            .into_iter()
            .map(|report| wire_report(report, sees))
            .collect();
        Ok(Payload::ListReports(v2::ReportPage {
            former_members: self.former_in_reports(&reports),
            reports,
            reached_end,
        }))
    }

    /// The former members reports name: who made them, whom they are about,
    /// who settled them, and whom the kept texts mention.
    fn former_in_reports(&mut self, reports: &[v2::Report]) -> Vec<v2::FormerMember> {
        let named = reports
            .iter()
            .flat_map(|report| [report.reporter_id, report.user_id, report.settled_by]);
        let mentioned = reports
            .iter()
            .filter_map(|report| report.message.as_ref()?.mentions.as_ref())
            .flat_map(|mentions| mentions.user_ids.iter().copied());
        self.former_members(named.chain(mentioned), MAX_FORMER_MEMBERS_PER_PAGE)
    }

    /// The reports whose audit entries the member who asks is sent; `None` is
    /// all. Next to a list that lacks the report, an entry would say that
    /// there is one about them.
    pub(super) fn audited_reports(&self, auth: &Authorized) -> Option<Vec<ReportId>> {
        self.reports.audited_for(self.report_reader(auth))
    }

    /// The open reports that go when `leaving` is no longer a member.
    pub(super) fn reports_lost_with(&self, leaving: UserId) -> Vec<ReportId> {
        self.reports
            .too_many_of_former(|user| user != leaving && self.d.members.contains_key(&user))
    }

    /// Forgets reports the database holds no more.
    pub(super) fn forget_reports(&mut self, gone: Vec<ReportId>) {
        for id in gone {
            self.reports.remove(id);
            self.reports_changed = true;
        }
    }

    /// Lets the settled reports go whose time is over.
    pub(super) fn expire_reports(&mut self) {
        for id in self.reports.expired(self.now) {
            if self.persist(|tx| tx.delete_report(id)).is_ok() {
                self.reports.remove(id);
            }
        }
    }

    // ------------------------------------------------------------------
    // The number of open reports
    // ------------------------------------------------------------------

    /// How many open reports a member may read: none without
    /// `ManageReports`.
    pub(super) fn open_reports_of(&self, member: &MemberState) -> u32 {
        let perm = Perm::new(&self.d, self.everyone, &self.local, member);
        if perm
            .server_wide(self.now)
            .contains(Permissions::MANAGE_REPORTS)
        {
            u32::try_from(self.reports.open(perm.report_reader())).unwrap_or(u32::MAX)
        } else {
            0
        }
    }

    /// Tells every session whose number of open reports is another than the
    /// one it was told: a report came, was settled or went, or the member gained
    /// or lost the right to read them.
    pub(super) fn tell_open_reports(&mut self) {
        let mut changed: BTreeMap<u32, Vec<SessionId>> = BTreeMap::new();
        for (id, session) in &self.sessions {
            let Some(told) = session.told_reports else {
                continue;
            };
            let open = self
                .d
                .members
                .get(&session.user)
                .map_or(0, |member| self.open_reports_of(member));
            if open != told {
                changed.entry(open).or_default().push(*id);
            }
        }
        for (open, sessions) in changed {
            for id in &sessions {
                if let Some(session) = self.sessions.get_mut(id) {
                    session.told_reports = Some(open);
                }
            }
            let event = v2::ReportsChanged { open };
            self.outbox
                .push(event::Body::ReportsChanged(event), sessions);
        }
    }
}
