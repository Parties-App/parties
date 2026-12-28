//! What members report to the administrators of a party, and what those do
//! about it: the dialog that reports, and the page that lists the reports.
//!
//! Both windows draw these. What a report quotes was written by others: the
//! views draw it as plain text.

use parties_proto::limits::MAX_REPORT_NOTE_CHARS;

use super::{Avatar, MessageId, ReportId, UserId};
use crate::msg;

/// Why something is reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReportReason {
    Spam,
    Insults,
    Explicit,
    Other,
}

impl ReportReason {
    /// In the order the dialog lists them.
    pub const ALL: [Self; 4] = [Self::Spam, Self::Insults, Self::Explicit, Self::Other];

    pub fn label(self) -> &'static str {
        match self {
            Self::Spam => msg::report_reason_spam(),
            Self::Insults => msg::report_reason_insults(),
            Self::Explicit => msg::report_reason_explicit(),
            Self::Other => msg::report_reason_other(),
        }
    }

    /// A short name for element ids: "insults".
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Spam => "spam",
            Self::Insults => "insults",
            Self::Explicit => "explicit",
            Self::Other => "other",
        }
    }
}

/// What is reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReportSubject {
    Message(MessageId),
    Member(UserId),
}

/// The dialog that reports a message or a person.
#[derive(Clone, Debug, PartialEq)]
pub struct ReportDialog {
    pub subject: ReportSubject,
    /// The name of the party whose administrators read it.
    pub party: String,
    /// The person who is reported, or who wrote the message.
    pub name: String,
    pub avatar: Avatar,
    /// What the message says, or which files it is. Empty for a person.
    pub excerpt: String,
    /// The person owns the party, so they can read the report.
    pub about_owner: bool,
    /// None is taken when the dialog opens.
    pub reason: Option<ReportReason>,
    /// The text in the field.
    pub note: String,
    /// The report is on its way: nothing can be changed or closed.
    pub sending: bool,
    /// Why the party did not take it, in a sentence.
    pub refused: Option<String>,
    /// What is reported is not there any more: sending it again is no use.
    pub gone: bool,
    /// Whether the party can be reached.
    pub connected: bool,
}

impl ReportDialog {
    pub fn title(&self) -> String {
        match self.subject {
            ReportSubject::Message(_) => msg::report_message_title().to_owned(),
            ReportSubject::Member(_) => msg::report_person_title(&self.name),
        }
    }

    /// The line over the reasons.
    pub fn question(&self) -> &'static str {
        match self.subject {
            ReportSubject::Message(_) => msg::report_why_message(),
            ReportSubject::Member(_) => msg::report_why_person(),
        }
    }

    /// Who will read the report.
    pub fn who_sees(&self) -> String {
        if self.about_owner {
            msg::report_who_sees_owner(&self.party, &self.name)
        } else {
            msg::report_who_sees(&self.party, &self.name)
        }
    }

    /// "12 of 500", under the rule of the server.
    pub fn note_count(&self) -> String {
        count_of_note(&self.note)
    }

    pub const fn can_send(&self) -> bool {
        self.reason.is_some() && !self.sending && !self.gone && self.connected
    }

    /// Takes `note` as far as a report holds it.
    pub fn set_note(&mut self, note: String) {
        self.note = match fitting_note(&note) {
            Some(fitting) => fitting,
            None => note,
        };
    }
}

/// What the count over the field says while it holds `note`.
pub fn count_of_note(note: &str) -> String {
    let count = u32::try_from(note.chars().count()).unwrap_or(u32::MAX);
    let most = u32::try_from(MAX_REPORT_NOTE_CHARS).unwrap_or(u32::MAX);
    msg::report_note_count(count, most)
}

/// What a report takes of `note`, when that is not all of it: a note holds
/// so many characters and no U+0000.
pub fn fitting_note(note: &str) -> Option<String> {
    let fits = note.chars().count() <= MAX_REPORT_NOTE_CHARS && !note.contains('\0');
    (!fits).then(|| {
        let kept = note.chars().filter(|character| *character != '\0');
        kept.take(MAX_REPORT_NOTE_CHARS).collect()
    })
}

/// What became of a report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReportOutcome {
    DealtWith,
    /// There was nothing to do about it.
    Dismissed,
}

impl ReportOutcome {
    pub fn label(self) -> &'static str {
        match self {
            Self::DealtWith => msg::report_dealt_with(),
            Self::Dismissed => msg::report_dismissed(),
        }
    }

    /// Who settled a report, at the end of its row.
    pub fn by(self, name: &str) -> String {
        match self {
            Self::DealtWith => msg::reports_dealt_with_by(name),
            Self::Dismissed => msg::reports_dismissed_by(name),
        }
    }
}

/// The page of the reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reports {
    pub state: ReportsState,
    /// The lists are there, and could not be loaded again when something
    /// changed: they are old.
    pub stale: bool,
    /// They are on their way, whether or not there are any on show.
    pub loading: bool,
    /// Newest first, as the other list.
    pub open: ReportList,
    pub settled: ReportList,
    /// The report that is opened, whole.
    pub shown: Option<OpenedReport>,
}

/// Whether the lists are there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReportsState {
    #[default]
    Loading,
    Failed,
    Ready,
}

impl Reports {
    /// The reports of one of the two lists.
    pub const fn list(&self, settled: bool) -> &ReportList {
        if settled { &self.settled } else { &self.open }
    }

    /// Neither an open nor a settled one.
    pub fn is_empty(&self) -> bool {
        self.open.rows.is_empty() && self.settled.rows.is_empty()
    }

    /// Whether `report` is the one that is opened.
    pub fn shows(&self, report: ReportId) -> bool {
        self.shown.as_ref().is_some_and(|shown| shown.id == report)
    }
}

/// The open reports, or the settled ones, as far as they are loaded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReportList {
    pub rows: Vec<ReportRow>,
    pub has_older: bool,
    pub loading_older: bool,
}

/// A report in its list.
#[derive(Clone, Debug, PartialEq)]
pub struct ReportRow {
    pub id: ReportId,
    /// The person who is reported, or who wrote the message.
    pub name: String,
    pub avatar: Avatar,
    pub reason: ReportReason,
    /// About a message, or else about the person.
    pub about_message: bool,
    /// What the message says; for a person the note. May be empty.
    pub excerpt: String,
    /// When it was made: "18:52", "Yesterday 22:14", "24 Dec 2026".
    pub when: String,
    /// The same where there is little room: "18:52", "Yesterday",
    /// "24 Dec 2026".
    pub when_short: String,
    /// "Reported by Sara", or what became of it and who said so.
    pub by: String,
}

impl ReportRow {
    /// What the report is about, for who cannot see the sign.
    pub fn about(&self) -> &'static str {
        if self.about_message {
            msg::reports_about_message()
        } else {
            msg::reports_about_person()
        }
    }
}

/// One report, with what the reader may do about it.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenedReport {
    pub id: ReportId,
    pub user: UserId,
    pub name: String,
    pub avatar: Avatar,
    /// Since when they are a member, or that they are none any more.
    pub standing: String,
    pub reason: ReportReason,
    pub reporter: String,
    /// "Today 18:52".
    pub when: String,
    /// Where the message is, or that the reader cannot see it. `None` for a
    /// report of a person.
    pub channel: Option<String>,
    pub note: String,
    /// The message as it was when it was reported.
    pub message: Option<KeptMessage>,
    pub actions: ReportActions,
    /// What became of it, once somebody settled it.
    pub settled: Option<SettledReport>,
    /// The outcome is on its way to the party: nothing can be pressed.
    pub settling: bool,
    /// The person who is reported reads it: the owner of the party.
    pub about_reader: bool,
}

impl OpenedReport {
    /// The line over the two buttons that settle it.
    pub fn settle_hint(&self) -> String {
        if self.about_reader {
            msg::report_settle_hint_own().to_owned()
        } else {
            msg::report_settle_hint(&self.name)
        }
    }
}

/// The copy of a message a report keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptMessage {
    /// With its mentions as names. Links in it are no links.
    pub text: String,
    /// The names of its files. Nothing else of them is kept.
    pub files: Vec<String>,
    pub now: MessageNow,
}

/// Where the message itself is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageNow {
    There,
    Deleted,
    /// In a channel the reader cannot see, or that is gone.
    Hidden,
}

/// What the reader may do about a report that is not settled, and about a
/// settled one: only go to its message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReportActions {
    pub go_to_message: bool,
    pub delete_message: bool,
    pub kick: bool,
    pub ban: bool,
}

/// What became of a report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettledReport {
    pub outcome: ReportOutcome,
    /// "IceTroll, Today 19:04".
    pub by: String,
}
