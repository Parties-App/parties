//! What the window holds of the reports of the party in front, for as long
//! as their page is open, and which of its dialogs and pages an answer is
//! for.

use std::collections::{BTreeMap, BTreeSet};

use parties_proto::v2;

use super::ViewState;
use crate::live::effect::{ReportAsk, ReportCall};
use crate::live::limits::{MAX_PAGE_ROWS, MAX_REPORT_PAGE_PEOPLE};
use crate::live::source::SessionKey;
use crate::model::{Prompt, ReportsState};
use crate::msg;

/// The window's own part of the reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReportsView {
    /// The number of the dialog or the page that was opened last. An answer
    /// names the one it is for: one for another changes nothing in it.
    last: u32,
    /// The dialog that reports, by its number.
    pub dialog: u32,
    /// The page. Nothing is held while it is not in front, and nothing
    /// after the right to read it is gone.
    pub page: Option<ReportsPage>,
    /// How many reports the page had when it was left, for when it is come
    /// back to.
    left: Option<Left>,
}

/// How much was loaded of a page that is not in front any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Left {
    party: u64,
    /// Of the open and of the settled reports.
    rows: (usize, usize),
}

impl ReportsView {
    pub fn next_number(&mut self) -> u32 {
        self.last = self.last.wrapping_add(1);
        self.last
    }

    /// What is kept when the party goes from the front: the count, so that
    /// a late answer finds nothing of its number.
    pub fn without_a_party(&self) -> Self {
        Self {
            last: self.last,
            ..Self::default()
        }
    }

    /// The page is not in front any more. Nothing is kept of it but how much
    /// it had.
    pub fn leave_page(&mut self) {
        if let Some(page) = self.page.take() {
            self.left = Some(Left {
                party: page.party,
                rows: page.held(),
            });
        }
    }

    /// Opens the page of `party` anew. It asks for as much as it had when it
    /// was left.
    pub fn open_page(&mut self, party: u64, session: SessionKey) -> &mut ReportsPage {
        let number = self.next_number();
        let mut page = ReportsPage::new(number, party, session);
        if let Some(left) = self.left.take().filter(|left| left.party == party) {
            page.had = left.rows;
        }
        self.page.insert(page)
    }

    /// The page with this number, while it is the one that is open.
    pub fn page_of(&mut self, number: u32) -> Option<&mut ReportsPage> {
        self.page.as_mut().filter(|page| page.number == number)
    }
}

impl ViewState {
    /// Nobody makes this call, and nothing will be said of it: what waits
    /// for its answer waits no longer.
    pub fn report_not_asked(&mut self, ask: &ReportAsk) {
        let reports = &mut self.admin.reports;
        if let ReportCall::Send(_) = ask.call {
            if let Some(Prompt::Report(dialog)) = &mut self.prompt
                && reports.dialog == ask.number
            {
                dialog.sending = false;
                dialog.refused = Some(msg::too_busy().to_owned());
            }
            return;
        }
        let Some(page) = reports.page_of(ask.number) else {
            return;
        };
        match ask.call {
            ReportCall::Load { .. } => {
                page.not_loaded();
            }
            ReportCall::Older { settled, .. } => page.list(settled).loading_older = false,
            ReportCall::Settle { report, .. } => {
                page.settling.remove(&report);
            }
            // Nothing waits for these.
            ReportCall::Send(_)
            | ReportCall::GoTo { .. }
            | ReportCall::LeaveChat { .. }
            | ReportCall::DeleteMessage(_) => {}
        }
    }
}

/// The page of the reports of one party, over one session.
#[derive(Clone, Debug, PartialEq)]
pub struct ReportsPage {
    pub number: u32,
    pub party: u64,
    pub session: SessionKey,
    /// Whether there is something to show; a list that is there stays while
    /// it is loaded again.
    pub state: ReportsState,
    /// The lists could not be loaded again: those that are there are old.
    pub stale: bool,
    /// The party refused the lists: the user may not see them.
    pub refused: bool,
    /// How many reports were open when the lists were last asked for.
    pub asked_for: u32,
    /// The lists are on their way.
    pub loading: bool,
    /// The number of open reports was another while they were: what comes
    /// may be from before that, and they are asked for once more.
    pub behind: bool,
    pub open: ListedReports,
    pub settled: ListedReports,
    /// How many open and settled reports there were when the page was left.
    pub had: (usize, usize),
    /// The report that is opened: a copy of its own, for when its row goes.
    pub shown: Option<v2::Report>,
    /// The reports whose outcome is on its way to the party.
    pub settling: BTreeSet<u64>,
    /// People the reports name whom the session does not mirror, by id: at
    /// most [`MAX_REPORT_PAGE_PEOPLE`].
    pub people: BTreeMap<u64, v2::Member>,
}

impl ReportsPage {
    pub fn new(number: u32, party: u64, session: SessionKey) -> Self {
        Self {
            number,
            party,
            session,
            state: ReportsState::Loading,
            stale: false,
            refused: false,
            asked_for: 0,
            loading: false,
            behind: false,
            open: ListedReports::default(),
            settled: ListedReports::default(),
            had: (0, 0),
            shown: None,
            settling: BTreeSet::new(),
            people: BTreeMap::new(),
        }
    }

    pub fn list(&mut self, settled: bool) -> &mut ListedReports {
        if settled {
            &mut self.settled
        } else {
            &mut self.open
        }
    }

    /// How many open and settled reports there are, or were before the lists
    /// were let go of.
    pub fn held(&self) -> (usize, usize) {
        if self.state == ReportsState::Ready {
            (self.open.rows.len(), self.settled.rows.len())
        } else {
            self.had
        }
    }

    /// The lists did not come. Those that are there stay, and are old.
    pub fn not_loaded(&mut self) {
        self.loading = false;
        if self.state == ReportsState::Ready {
            self.stale = true;
        } else {
            self.state = ReportsState::Failed;
        }
    }

    /// Keeps `people` to name them, as far as there is room.
    pub fn take_people(&mut self, people: Vec<v2::Member>) {
        for person in people {
            if self.people.len() < MAX_REPORT_PAGE_PEOPLE
                || self.people.contains_key(&person.user_id)
            {
                self.people.insert(person.user_id, person);
            }
        }
    }

    /// A report the page holds, by its id.
    pub fn report(&self, id: u64) -> Option<&v2::Report> {
        let mut rows = self.open.rows.iter().chain(&self.settled.rows);
        rows.find(|report| report.id == id)
            .or(self.shown.as_ref().filter(|shown| shown.id == id))
    }

    /// Puts `report`, which was settled, in place of its open row, and into
    /// the opened report.
    pub fn take_settled(&mut self, report: &v2::Report) {
        self.open.rows.retain(|row| row.id != report.id);
        self.settled.insert(report.clone());
        if self.is_shown(report.id) {
            self.shown = Some(report.clone());
        }
    }

    /// Forgets a report that is gone, or that the user may not see any more.
    pub fn forget(&mut self, id: u64) {
        self.open.rows.retain(|row| row.id != id);
        self.settled.rows.retain(|row| row.id != id);
        if self.is_shown(id) {
            self.shown = None;
        }
    }

    /// Notes that the message a report is about is deleted.
    pub fn message_deleted(&mut self, message: u64) {
        let rows = self.open.rows.iter_mut().chain(&mut self.settled.rows);
        for report in rows.chain(&mut self.shown) {
            if let Some(kept) = &mut report.message
                && kept.message_id == message
            {
                kept.deleted = true;
            }
        }
    }

    pub fn is_shown(&self, id: u64) -> bool {
        self.shown.as_ref().is_some_and(|shown| shown.id == id)
    }
}

/// One of the two lists, as far as it is loaded: newest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListedReports {
    pub rows: Vec<v2::Report>,
    pub has_older: bool,
    pub loading_older: bool,
}

impl ListedReports {
    /// Puts a report where its age says. One older than what is loaded
    /// comes with the page it is on.
    fn insert(&mut self, report: v2::Report) {
        let at = self.rows.partition_point(|row| row.id > report.id);
        if self.rows.get(at).is_some_and(|row| row.id == report.id) {
            self.rows[at] = report;
        } else if at < self.rows.len() || !self.has_older {
            self.rows.insert(at, report);
            bound_reports(&mut self.rows, &mut self.has_older);
        }
    }
}

/// Keeps a list of reports within [`MAX_PAGE_ROWS`]: the newest stay, and
/// a list that is full has no older ones to load.
pub fn bound_reports(rows: &mut Vec<v2::Report>, has_older: &mut bool) {
    if rows.len() >= MAX_PAGE_ROWS {
        rows.truncate(MAX_PAGE_ROWS);
        *has_older = false;
    }
}
