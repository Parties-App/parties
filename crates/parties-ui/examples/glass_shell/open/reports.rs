//! The dialog that reports and the page of the reports, for `--open`.

use parties_ui::{
    ShellModel, fixtures,
    model::{
        MessageNow, OpenedReport, PartySettingsPage, Prompt, ReportActions, ReportDialog,
        ReportReason, Reports, ReportsState, ShellState,
    },
};

const LONG_NAME: &str = "Maximilian of the northern lighthouse";

/// Opens what `name` says about reports. Whether there is such a thing.
pub fn open(model: &ShellModel, name: &str) -> bool {
    let state = match name {
        "report" => dialog(true, |_| {}),
        "report-person" => dialog(false, |dialog| dialog.about_owner = true),
        "report-ready" => dialog(true, ready),
        "report-sending" => dialog(true, |dialog| {
            ready(dialog);
            dialog.sending = true;
        }),
        "report-refused" => dialog(true, refused),
        "report-refused-long" => dialog(true, |dialog| {
            refused(dialog);
            LONG_NAME.clone_into(&mut dialog.name);
            "The night shift of everybody who cannot sleep before a match"
                .clone_into(&mut dialog.party);
            dialog.about_owner = true;
        }),
        "reports-message" => opened(|_| {}),
        "reports-person" => {
            fixtures::glass_reports(&super::pictures(), Some(fixtures::REPORT_IVAN))
        }
        "reports-settled" => {
            fixtures::glass_reports(&super::pictures(), Some(fixtures::REPORT_SETTLED))
        }
        "reports-deleted" => opened(|report| {
            report.actions.go_to_message = false;
            report.actions.delete_message = false;
            if let Some(message) = &mut report.message {
                message.now = MessageNow::Deleted;
            }
        }),
        "reports-long" => opened(|report| {
            LONG_NAME.clone_into(&mut report.name);
            LONG_NAME.clone_into(&mut report.reporter);
            report.channel = Some("#everything-about-the-last-match".to_owned());
            if let Some(message) = &mut report.message {
                message.text = "And another thing that I have to say about it. ".repeat(20);
            }
        }),
        "reports-hidden" => opened(|report| {
            report.actions = ReportActions::default();
            report.channel = Some("One you cannot see".to_owned());
            if let Some(message) = &mut report.message {
                message.now = MessageNow::Hidden;
            }
        }),
        "reports-settling" => opened(|report| report.settling = true),
        "reports-loading" => page(|reports| *reports = Reports::default()),
        "reports-failed" => page(|reports| reports.state = ReportsState::Failed),
        "reports-none" => page(|reports| {
            reports.open.rows.clear();
            reports.settled.rows.clear();
        }),
        "reports-none-open" => page(|reports| reports.open.rows.clear()),
        "reports-refused" => {
            let mut state = page(|_| {});
            state.party.access.refused = vec![PartySettingsPage::Reports];
            state
        }
        _ => return false,
    };
    model.apply(state);
    true
}

fn dialog(about_message: bool, change: impl FnOnce(&mut ReportDialog)) -> ShellState {
    let mut state = fixtures::glass_report_dialog(&super::pictures(), about_message);
    if let Some(Prompt::Report(dialog)) = &mut state.prompt {
        change(dialog);
    }
    state
}

fn ready(dialog: &mut ReportDialog) {
    dialog.reason = Some(ReportReason::Insults);
    dialog.note = "It is the third time this week, always late in the evening.".to_owned();
}

fn refused(dialog: &mut ReportDialog) {
    ready(dialog);
    dialog.refused = Some("There are too many reports right now. Try again later.".to_owned());
}

fn page(change: impl FnOnce(&mut Reports)) -> ShellState {
    let mut state = fixtures::glass_reports(&super::pictures(), None);
    change(&mut state.party_admin.reports);
    if state.party_admin.reports.open.rows.is_empty() {
        state.party.access.open_reports = 0;
    }
    state
}

fn opened(change: impl FnOnce(&mut OpenedReport)) -> ShellState {
    let mut state = fixtures::glass_reports(&super::pictures(), Some(fixtures::REPORT_MAKS));
    if let Some(report) = &mut state.party_admin.reports.shown {
        change(report);
    }
    state
}
