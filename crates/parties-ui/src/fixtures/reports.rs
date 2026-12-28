//! What members of Night Shift reported, as the frames of the design draw
//! it, and the dialog that reports.

use super::{Pictures, glass_shell};
use crate::model::{
    Avatar, KeptMessage, MessageId, MessageNow, OpenedReport, PartySettingsPage, Prompt,
    ReportActions, ReportDialog, ReportId, ReportList, ReportOutcome, ReportReason, ReportRow,
    ReportSubject, Reports, ReportsState, SettledReport, ShellState, UserId,
};
use crate::msg;

/// The report the frames open: about a message of Maks.
pub const REPORT_MAKS: ReportId = ReportId(9);
/// The one about a person.
pub const REPORT_IVAN: ReportId = ReportId(7);
/// One somebody has settled.
pub const REPORT_SETTLED: ReportId = ReportId(6);

/// When a report was made: in the list, there with little room, and in full.
struct When {
    row: String,
    short: String,
    full: String,
}

/// A report of the fixture, whole.
pub(super) struct Report {
    id: ReportId,
    user: (u64, &'static str),
    reason: ReportReason,
    /// The text of the message; a report without one is about the person.
    message: Option<&'static str>,
    file: Option<&'static str>,
    note: &'static str,
    when: When,
    reporter: &'static str,
    settled: Option<(ReportOutcome, &'static str)>,
}

fn all() -> Vec<Report> {
    let today = |clock: &str| {
        let full = msg::date_time(msg::day_today(), clock);
        When {
            row: clock.to_owned(),
            short: clock.to_owned(),
            full,
        }
    };
    let yesterday = |clock: &str| {
        let full = msg::date_time(msg::day_yesterday(), clock);
        When {
            row: full.clone(),
            short: msg::day_yesterday().to_owned(),
            full,
        }
    };
    let december = |day: u32| {
        let day = msg::date(day, 12, 2026);
        When {
            row: day.clone(),
            full: msg::date_time(&day, "21:10"),
            short: day,
        }
    };
    let spam = "Cheap skins, only today, first ten people pay half. Write to me.";
    let report = |id, user, reason, message, when, reporter| Report {
        id: ReportId(id),
        user,
        reason,
        message,
        file: None,
        note: "",
        when,
        reporter,
        settled: None,
    };
    let (dealt_with, dismissed) = (ReportOutcome::DealtWith, ReportOutcome::Dismissed);
    use ReportReason::{Insults, Other, Spam};
    vec![
        Report {
            file: Some("last-round.png"),
            note: "It is the third time this week, always late in the evening.",
            ..report(
                REPORT_MAKS.0,
                (5, "Maks"),
                Insults,
                Some(
                    "You play like a bot. Leave before I make you, and take your friend with you.",
                ),
                today("18:52"),
                "Sara",
            )
        },
        report(8, (7, "Liam"), Spam, Some(spam), today("17:20"), "Maya"),
        Report {
            note: "Plays loud music over everybody in General and does not stop when asked.",
            ..report(
                REPORT_IVAN.0,
                (4, "ivan"),
                Other,
                None,
                yesterday("22:14"),
                "IceTroll",
            )
        },
        Report {
            settled: Some((dismissed, "tuxick")),
            ..report(
                REPORT_SETTLED.0,
                (5, "Maks"),
                Insults,
                Some("Somebody take the microphone away from this clown."),
                december(24),
                "ivan",
            )
        },
        Report {
            settled: Some((dismissed, "tuxick")),
            ..report(
                5,
                (6, "Maya"),
                Other,
                Some("I will not be there on Friday, sorry."),
                december(21),
                "Liam",
            )
        },
        Report {
            settled: Some((dealt_with, "IceTroll")),
            ..report(4, (7, "Liam"), Spam, Some(spam), december(20), "Sara")
        },
    ]
}

fn row(pictures: &Pictures, report: &Report) -> ReportRow {
    let (_, name) = report.user;
    ReportRow {
        id: report.id,
        name: name.to_owned(),
        avatar: avatar(pictures, name),
        reason: report.reason,
        about_message: report.message.is_some(),
        excerpt: report.message.unwrap_or(report.note).to_owned(),
        when: report.when.row.clone(),
        when_short: report.when.short.clone(),
        by: match report.settled {
            Some((outcome, by)) => outcome.by(by),
            None => msg::reports_reported_by(report.reporter),
        },
    }
}

/// The design draws some without a picture of ours.
fn avatar(pictures: &Pictures, name: &str) -> Avatar {
    match name {
        "Liam" => Avatar::monogram(name),
        name => pictures.avatar(name),
    }
}

/// The page with both lists, and older reports than those.
pub(super) fn reports(pictures: &Pictures) -> Reports {
    let (settled, open): (Vec<Report>, Vec<Report>) = all()
        .into_iter()
        .partition(|report| report.settled.is_some());
    let list = |reports: &[Report], has_older| ReportList {
        rows: reports.iter().map(|report| row(pictures, report)).collect(),
        has_older,
        loading_older: false,
    };
    Reports {
        stale: false,
        loading: false,
        state: ReportsState::Ready,
        open: list(&open, false),
        settled: list(&settled, true),
        shown: None,
    }
}

/// One report of the fixture as it is opened, with the picture of its row.
pub(super) fn opened(id: ReportId, avatar: Avatar) -> Option<OpenedReport> {
    let report = all().into_iter().find(|report| report.id == id)?;
    let (user, name) = report.user;
    let about_message = report.message.is_some();
    let open = report.settled.is_none();
    Some(OpenedReport {
        id,
        user: UserId(user),
        name: name.to_owned(),
        avatar,
        standing: msg::report_member_since(&msg::date(12, 3, 2026)),
        reason: report.reason,
        reporter: report.reporter.to_owned(),
        when: report.when.full.clone(),
        channel: about_message.then(|| "#general".to_owned()),
        note: report.note.to_owned(),
        message: report.message.map(|text| KeptMessage {
            text: text.to_owned(),
            files: report.file.map(str::to_owned).into_iter().collect(),
            now: MessageNow::There,
        }),
        actions: ReportActions {
            go_to_message: about_message,
            delete_message: about_message && open,
            kick: open,
            ban: open,
        },
        settled: report.settled.map(|(outcome, by)| SettledReport {
            outcome,
            by: msg::report_settled_by(by, &report.when.full),
        }),
        settling: false,
        about_reader: false,
    })
}

/// The page of the reports, with one of them opened.
pub fn glass_reports(pictures: &Pictures, shown: Option<ReportId>) -> ShellState {
    let mut state = super::glass_party_settings(pictures, PartySettingsPage::Reports);
    show(&mut state, shown);
    state
}

/// Opens a report of the page, or closes the one that is opened.
pub(super) fn show(state: &mut ShellState, report: Option<ReportId>) {
    let page = &mut state.party_admin.reports;
    page.shown = report.and_then(|id| {
        let rows = page.open.rows.iter().chain(&page.settled.rows);
        let row = rows.clone().find(|row| row.id == id)?;
        opened(id, row.avatar.clone())
    });
}

/// The dialog over the chat that reports a message of Maks, or Maks.
pub fn glass_report_dialog(pictures: &Pictures, about_message: bool) -> ShellState {
    let mut state = glass_shell(pictures);
    state.prompt = Some(Prompt::Report(ReportDialog {
        subject: if about_message {
            ReportSubject::Message(MessageId(4))
        } else {
            ReportSubject::Member(UserId(5))
        },
        party: state.party.name.clone(),
        name: "Maks".to_owned(),
        avatar: pictures.avatar("Maks"),
        excerpt: if about_message {
            "You play like a bot. Leave before I make you, and take your friend with you."
                .to_owned()
        } else {
            String::new()
        },
        about_owner: false,
        reason: None,
        note: String::new(),
        sending: false,
        refused: None,
        gone: false,
        connected: true,
    }));
    state
}
