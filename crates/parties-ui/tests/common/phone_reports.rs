//! The pages of the reports on the phone, opened as a finger opens them.

use parties_ui::{
    fixtures::{self, Pictures, REPORT_MAKS},
    model::{CenterView, OpenedReport, ReportId, ReportRow, Reports, ShellState},
};

use super::{
    looks::safe_area,
    phone::{Phone, SIZE},
};

/// The party in front with its reports.
pub fn party() -> ShellState {
    let mut state = fixtures::glass_shell(&Pictures::none());
    state.party.owned = false;
    state.center = CenterView::Lists;
    state
}

/// The id of the row of `report`.
pub fn row(report: ReportId) -> String {
    format!("phone-report-row-{}", report.0)
}

pub fn list_at(state: ShellState, size: (u32, u32)) -> Phone {
    let mut phone = Phone::sized(state, size, safe_area(size));
    phone.press("phone-party-more");
    phone.tap_in_sheet("phone-party-menu-reports");
    assert_eq!(phone.title(), "Reports");
    phone.sent();
    phone
}

/// The list, with the reports changed before the phone starts.
pub fn list(change: impl FnOnce(&mut Reports)) -> Phone {
    let mut state = party();
    change(&mut state.party_admin.reports);
    list_at(state, SIZE)
}

/// `count` open reports, the newest first.
pub fn many(reports: &mut Reports, count: u64) {
    let one = reports.open.rows[0].clone();
    let numbers = (1..=count).rev();
    reports.open.rows = numbers
        .map(|number| ReportRow {
            id: ReportId(1000 + number),
            name: format!("Member {number}"),
            ..one.clone()
        })
        .collect();
}

/// The page of `report` over the list.
pub fn report_at(report: ReportId, size: (u32, u32)) -> Phone {
    let mut phone = list_at(party(), size);
    phone.press(&row(report));
    assert_eq!(phone.title(), "Report");
    phone.sent();
    phone
}

pub fn edit(phone: &mut Phone, change: impl FnOnce(&mut OpenedReport)) {
    phone.change(|state| {
        let shown = state.party_admin.reports.shown.as_mut();
        change(shown.expect("a report is opened"));
    });
}

/// The page of the report about a message of Maks, which is then changed.
pub fn opened(change: impl FnOnce(&mut OpenedReport)) -> Phone {
    let mut phone = report_at(REPORT_MAKS, SIZE);
    edit(&mut phone, change);
    phone
}

/// Every text drawn twice as large, as the system may be told to.
pub fn twice_as_large(phone: &mut Phone) {
    phone.window.app.theme().set_text_scale(2.0);
    phone.settle();
}
