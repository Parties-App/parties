//! What the window asks of the reports of a party, and what comes back.

use parties_core::{ChatError, RequestError};
use parties_proto::v2;

use crate::live::source::SessionKey;
use crate::model::ReportOutcome;

/// A call about the reports of the party of a session.
#[derive(Clone, Debug, PartialEq)]
pub struct ReportAsk {
    pub session: SessionKey,
    pub party: u64,
    /// The dialog or the page that asks, which the answer is for.
    pub number: u32,
    pub call: ReportCall,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ReportCall {
    Send(v2::SubmitReport),
    /// Load the newest reports of both lists: as many as were loaded, and
    /// at least a page. `shown` is the report that is opened, which is read
    /// by itself when neither list has it.
    Load {
        open: usize,
        settled: usize,
        shown: Option<u64>,
    },
    /// Load the page before a report of one of the lists.
    Older {
        settled: bool,
        before: u64,
    },
    Settle {
        report: u64,
        outcome: ReportOutcome,
    },
    /// Move the chat of a channel to a message, which opens the chat.
    GoTo {
        channel: u64,
        message: u64,
    },
    /// Close the chat that was opened for a message nobody waited for.
    LeaveChat {
        channel: u64,
    },
    DeleteMessage(u64),
}

/// What a call about reports led to.
#[derive(Clone, Debug, PartialEq)]
pub struct ReportAnswer {
    pub session: SessionKey,
    pub party: u64,
    pub number: u32,
    pub done: ReportDone,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ReportDone {
    Sent(Result<(), RequestError>),
    Loaded {
        /// The report that was opened when the lists were asked for.
        shown: Option<u64>,
        result: Result<LoadedReports, RequestError>,
    },
    Older {
        settled: bool,
        before: u64,
        result: Result<ReportRows, RequestError>,
    },
    Settled {
        report: u64,
        outcome: ReportOutcome,
        result: Result<(), RequestError>,
        /// The report as it is, when somebody else had settled it.
        now: Option<SettledBy>,
    },
    WentTo {
        channel: u64,
        message: u64,
        /// The chat was opened for it, and was not open before.
        opened: bool,
        result: Result<(), ChatError>,
    },
    MessageDeleted {
        message: u64,
        result: Result<(), RequestError>,
    },
}

/// Both lists, newest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadedReports {
    pub open: ReportRows,
    pub settled: ReportRows,
    /// The report that is opened, when it is in neither list and the party
    /// still shows it.
    pub shown: Option<v2::Report>,
}

/// A run of one list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReportRows {
    pub rows: Vec<v2::Report>,
    pub has_older: bool,
    /// People the reports name whom the session does not mirror.
    pub people: Vec<v2::Member>,
}

/// A report somebody else settled, and what they are called.
#[derive(Clone, Debug, PartialEq)]
pub struct SettledBy {
    pub report: v2::Report,
    /// Empty when nobody knows.
    pub name: String,
}

/// What an outcome is on the wire.
pub const fn wire_outcome(outcome: ReportOutcome) -> v2::ReportState {
    match outcome {
        ReportOutcome::DealtWith => v2::ReportState::DealtWith,
        ReportOutcome::Dismissed => v2::ReportState::Dismissed,
    }
}
