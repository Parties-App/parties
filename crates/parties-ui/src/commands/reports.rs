//! What is asked for about reports: making one, and working through those
//! that members made.
//!
//! "Send report" is [`Command::AcceptPrompt`](super::Command::AcceptPrompt)
//! and closing the dialog [`Command::CancelPrompt`](super::Command::CancelPrompt),
//! as in every small dialog: the note is in the field they all share.

use crate::model::{ReportId, ReportOutcome, ReportReason, ReportSubject};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportCommand {
    /// Open the dialog that reports a message or a person.
    Ask(ReportSubject),
    /// Take a reason in that dialog.
    SetReason(ReportReason),
    /// Load the page of the reports again, after it failed to load.
    Load,
    /// Load the reports before the oldest one of a list.
    LoadOlder { settled: bool },
    /// Open a report of the page, or close the one that is opened.
    Show(Option<ReportId>),
    /// Leave the page for the message the opened report is about, wherever
    /// it is.
    GoToMessage(ReportId),
    /// Ask before the message the opened report is about is deleted.
    AskDeleteMessage(ReportId),
    /// Say what became of the opened report. There is no way back.
    Settle {
        report: ReportId,
        outcome: ReportOutcome,
    },
}
