//! Which page of the party's settings is open, and what is opened on it.

use std::sync::Arc;

use super::ShellModel;
use crate::model::{OpenedReport, PartyPlugins, PartySettingsPage, ReportId, Reports};

impl ShellModel {
    /// The page of the party's settings that is open, if any.
    pub fn party_settings(&self) -> Option<PartySettingsPage> {
        self.inner.signals.party_settings.get()
    }

    /// The lists of the reports, and the one that is opened.
    pub(crate) fn reports(&self) -> Reports {
        let party_admin = &self.inner.signals.party_admin;
        party_admin.with(|admin| admin.reports.clone())
    }

    /// The plugins of the party.
    pub(crate) fn plugins(&self) -> Arc<PartyPlugins> {
        let party_admin = &self.inner.signals.party_admin;
        party_admin.with(|admin| Arc::clone(&admin.plugins))
    }

    /// The report that is opened, whole.
    pub(crate) fn report_shown(&self) -> Option<OpenedReport> {
        let party_admin = &self.inner.signals.party_admin;
        party_admin.with(|admin| admin.reports.shown.clone())
    }

    /// The report that is opened, by its id.
    pub(crate) fn opened_report(&self) -> Option<ReportId> {
        self.inner.signals.party_admin.with(|admin| {
            let shown = admin.reports.shown.as_ref();
            shown.map(|report| report.id)
        })
    }
}
