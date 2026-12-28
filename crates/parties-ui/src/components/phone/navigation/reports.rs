//! The pages of the reports of a party: opened by the phone, and followed
//! where the state goes on by itself.
//!
//! The state leads: the page of one report is over the list while the state
//! says that one is opened, whatever opened it, and goes when that is closed
//! or gone. "Go to message" leaves the reports in the state for the chat, and
//! the phone goes with it.

use std::sync::PoisonError;

use super::{Navigation, Place, Tab};
use crate::{
    commands::{Command, ReportCommand},
    model::{CenterView, PartySettingsPage, ReportId, View},
};

/// What was on show of the reports when the state was looked at last.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Seen {
    /// Their page was open in the state.
    is_open: bool,
    report: Option<ReportId>,
}

impl Navigation {
    /// Opens the reports of the party in front over its page.
    pub(in crate::components::phone) fn open_reports(&self) {
        self.model.dispatch(Command::CloseMenus);
        self.open(Place::Reports);
    }

    /// Opens a report. Its page comes once the state has it.
    pub(in crate::components::phone) fn open_report(&self, report: ReportId) {
        let show = ReportCommand::Show(Some(report));
        self.model.dispatch(Command::Reports(show));
    }

    /// Takes away the pages over the one of the party.
    pub(super) fn to_party(&self) {
        let parties = self.router(Tab::Parties);
        let is_over = || {
            let place = Place::at(Tab::Parties, &parties.path().get_untracked());
            place.is_over(Place::Party)
        };
        while is_over() {
            if !parties.back() {
                return;
            }
        }
    }

    /// Follows the reports where the state went on without the phone: to a
    /// report or away from it, to the message of one, and to nothing at all
    /// once the user may not read them.
    pub(super) fn follow_reports(&self) {
        let shown = self.shown();
        let now = Seen {
            is_open: shown.party_settings == Some(PartySettingsPage::Reports),
            report: shown.report,
        };
        let before = {
            let mut seen = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::replace(&mut *seen, now)
        };
        let router = self.router(Tab::Parties);
        let place = Place::at(Tab::Parties, &router.path().get());
        if !matches!(place, Place::Reports | Place::Report) {
            return;
        }
        let is_in_front = self.place() == place;
        if !self.model.party().access.reads_reports() {
            self.to_party();
            if is_in_front {
                self.tell(shown.party);
            }
            return;
        }
        if place == Place::Report && before.report.is_some() && now.report.is_none() {
            router.back();
        }
        let went_to_message = before.is_open
            && shown.party_settings.is_none()
            && shown.center == CenterView::Chat
            && matches!(shown.view, View::Party(_));
        if !is_in_front {
            return;
        }
        if went_to_message {
            // The list stays under the tab of the parties: the report is
            // still to be settled.
            self.to_root(Tab::Chat);
            self.open(Place::Channel);
        } else if place == Place::Reports && now.report.is_some() && before.report != now.report {
            router.push(Place::Report.path());
        }
    }
}

#[cfg(test)]
#[path = "reports_tests.rs"]
mod tests;
