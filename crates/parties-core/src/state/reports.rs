//! What the mirror holds about reports
//! (`docs/architecture/07-server-management.md` section 12).
//!
//! It holds two things, both told by the server: whether it takes reports,
//! and how many open ones the member may read. The reports themselves are a
//! list a view fetches with `ListReports`.

use parties_proto::limits::{
    MAX_ATTACHMENTS_PER_MESSAGE, MAX_FILE_NAME_CHARS, MAX_MENTIONS_PER_MESSAGE,
    MAX_MESSAGE_CHARS_CEILING, MAX_REPORT_NOTE_CHARS,
};
use parties_proto::v2::{Ready, Report, ReportedMessage, ReportsChanged};
use parties_proto::version::FEATURE_REPORTS;

use super::SessionState;
use super::change::Change;
use super::texts::cut;

/// What a session knows of the reports of its server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Reports {
    /// The server takes reports: `SubmitReport`, `ListReports` and
    /// `SettleReport` are requests it knows. `false` for a server from
    /// before them, where a client offers none of it.
    pub taken: bool,
    /// How many open reports the member may read, for a member with
    /// `ManageReports`; 0 for everybody else. The server says so when it
    /// changes ([`Change::Reports`]).
    pub open: u32,
}

impl SessionState {
    /// Takes in which optional features the connection uses.
    pub(crate) fn use_features(&mut self, features: &[String]) {
        self.reports.taken = takes_reports(features);
    }

    /// Takes in the number of a new snapshot.
    pub(super) fn reports_of(&mut self, ready: &Ready) {
        self.reports.open = ready.open_reports;
    }

    pub(super) fn reports_changed(&mut self, changed: ReportsChanged, changes: &mut Vec<Change>) {
        if self.reports.open != changed.open {
            self.reports.open = changed.open;
            changes.push(Change::Reports);
        }
    }
}

fn takes_reports(features: &[String]) -> bool {
    features.iter().any(|feature| feature == FEATURE_REPORTS)
}

/// The longest text of a message any server allows, in characters.
const MAX_TEXT_CHARS: usize = MAX_MESSAGE_CHARS_CEILING as usize;

/// Holds what a report quotes to the length it may have.
pub(super) fn cut_report(report: &mut Report) {
    cut(&mut report.note, MAX_REPORT_NOTE_CHARS);
    report.message.iter_mut().for_each(cut_message);
}

fn cut_message(message: &mut ReportedMessage) {
    cut(&mut message.text, MAX_TEXT_CHARS);
    message
        .attachment_names
        .truncate(MAX_ATTACHMENTS_PER_MESSAGE);
    for name in &mut message.attachment_names {
        cut(name, MAX_FILE_NAME_CHARS);
    }
    if let Some(mentions) = &mut message.mentions {
        mentions.user_ids.truncate(MAX_MENTIONS_PER_MESSAGE);
        mentions.role_ids.truncate(MAX_MENTIONS_PER_MESSAGE);
    }
}

#[cfg(test)]
mod tests {
    use parties_proto::v2::Mentions;

    use super::*;

    #[test]
    fn a_server_from_before_the_reports_takes_none() {
        assert!(!takes_reports(&[]));
        assert!(!takes_reports(&["time-travel".to_owned()]));
        assert!(takes_reports(&[
            "time-travel".to_owned(),
            "reports".to_owned()
        ]));
    }

    #[test]
    fn what_a_report_quotes_is_cut_to_what_a_message_may_hold() {
        let mut report = Report {
            note: "\u{2003}".repeat(5000),
            message: Some(ReportedMessage {
                text: "\u{2003}".repeat(MAX_TEXT_CHARS + 1),
                attachment_names: vec!["n".repeat(5000); 40],
                mentions: Some(Mentions {
                    user_ids: vec![1; 400],
                    role_ids: vec![1; 400],
                    everyone: false,
                }),
                ..ReportedMessage::default()
            }),
            ..Report::default()
        };
        cut_report(&mut report);
        assert_eq!(report.note.chars().count(), MAX_REPORT_NOTE_CHARS);
        let message = report.message.expect("the message stays");
        assert_eq!(message.text.chars().count(), MAX_TEXT_CHARS);
        assert_eq!(message.attachment_names.len(), MAX_ATTACHMENTS_PER_MESSAGE);
        assert_eq!(message.attachment_names[0].len(), MAX_FILE_NAME_CHARS);
        let mentions = message.mentions.expect("the mentions stay");
        assert_eq!(mentions.user_ids.len(), MAX_MENTIONS_PER_MESSAGE);
        assert_eq!(mentions.role_ids.len(), MAX_MENTIONS_PER_MESSAGE);
    }
}
