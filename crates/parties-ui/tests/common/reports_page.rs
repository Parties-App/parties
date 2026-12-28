//! The page of the reports in the settings of the party, on the desktop.

use parties_ui::{
    fixtures::{self, Pictures},
    model::{ReportId, Reports, ShellState},
};

use super::Harness;

/// The page with a report opened, in a window of the size of the design.
pub fn page(shown: Option<ReportId>) -> ShellState {
    fixtures::glass_reports(&Pictures::none(), shown)
}

pub fn with_reports(change: impl FnOnce(&mut Reports)) -> Harness {
    let mut state = page(None);
    change(&mut state.party_admin.reports);
    Harness::with(state)
}

pub fn reports(shell: &Harness) -> Reports {
    shell.model.snapshot().party_admin.reports
}
