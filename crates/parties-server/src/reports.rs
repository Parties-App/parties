//! Which reports a server holds, and what may be done with them
//! (`docs/architecture/07-server-management.md` section 12).
//!
//! [`ReportBook`] is the part of every report the rules need: who made it,
//! whom and what it is about, and when it was settled. It is held in memory
//! and bounded by [`MAX_REPORTS`]. What a report says, the kept message and
//! the note, is in the database only ([`crate::storage`]).

use std::collections::BTreeMap;

use parties_perm::{Timestamp, UserId};
use parties_proto::ids::{MessageId, TimeSortableId};
use parties_proto::limits::{
    MAX_OPEN_REPORTS_OF_FORMER_MEMBERS, MAX_OPEN_REPORTS_PER_MEMBER, MAX_REPORTS,
    MAX_REPORTS_PER_WINDOW, REPORT_RETENTION, REPORT_WINDOW,
};

use crate::ids::ReportId;

/// What a report is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subject {
    /// The person: the author of the message, or the member.
    pub user: UserId,
    /// The message, when it is about one.
    pub message: Option<MessageId>,
}

/// One report, as much of it as the rules need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReportEntry {
    /// Who made it.
    pub reporter: UserId,
    /// What it is about.
    pub subject: Subject,
    /// When it was settled; `None` while it is open.
    pub settled_at: Option<Timestamp>,
}

/// Who reads the reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    /// The owner of the server, or a member who stands where the owner
    /// stands: every report.
    Owner,
    /// Anybody else: the reports about themselves do not exist for them. That
    /// is about this membership: whoever left and joined again has another
    /// identifier, and the reports about their former one are like those about
    /// anybody.
    Member(UserId),
}

impl Reader {
    /// Whether this reader may know of the report.
    fn sees(self, entry: &ReportEntry) -> bool {
        match self {
            Self::Owner => true,
            Self::Member(user) => entry.subject.user != user,
        }
    }
}

/// Why a new report is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportRefusal {
    /// The member made [`MAX_REPORTS_PER_WINDOW`] reports within
    /// [`REPORT_WINDOW`].
    TooManyAtOnce,
    /// The member has [`MAX_OPEN_REPORTS_PER_MEMBER`] open reports.
    TooManyOpen,
    /// The server holds [`MAX_REPORTS`] reports and all of them are open.
    Full,
}

/// What to do with a new report that is not refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    /// The member has an open report about the same thing: nothing changes.
    Known,
    /// The report is kept, in the place of this settled one when the server
    /// holds as many as it may.
    New {
        /// The settled report that goes.
        replaces: Option<ReportId>,
    },
}

/// The reports of a server. See the module.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReportBook(BTreeMap<ReportId, ReportEntry>);

impl FromIterator<(ReportId, ReportEntry)> for ReportBook {
    fn from_iter<I: IntoIterator<Item = (ReportId, ReportEntry)>>(entries: I) -> Self {
        Self(entries.into_iter().collect())
    }
}

/// When a report was made: its identifier says so.
fn made_at(id: ReportId) -> Timestamp {
    Timestamp(TimeSortableId::from_raw(id.0).map_or(0, TimeSortableId::unix_ms))
}

fn after(at: Timestamp, wait: core::time::Duration) -> Timestamp {
    let wait = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
    Timestamp(at.0.saturating_add(wait))
}

impl ReportBook {
    /// Whether `reporter` may report `subject` at `now`, and what goes for
    /// it.
    ///
    /// # Errors
    ///
    /// A [`ReportRefusal`] names the bound that is reached.
    pub fn admit(
        &self,
        reporter: UserId,
        subject: Subject,
        now: Timestamp,
    ) -> Result<Admission, ReportRefusal> {
        let mut own = 0;
        let mut own_open = 0;
        for (id, entry) in self
            .0
            .iter()
            .filter(|(_, entry)| entry.reporter == reporter)
        {
            if entry.settled_at.is_none() {
                if entry.subject == subject {
                    return Ok(Admission::Known);
                }
                own_open += 1;
            }
            own += usize::from(after(made_at(*id), REPORT_WINDOW) > now);
        }
        if own_open >= MAX_OPEN_REPORTS_PER_MEMBER {
            return Err(ReportRefusal::TooManyOpen);
        }
        if own >= MAX_REPORTS_PER_WINDOW {
            return Err(ReportRefusal::TooManyAtOnce);
        }
        if self.0.len() < MAX_REPORTS {
            return Ok(Admission::New { replaces: None });
        }
        let oldest = self
            .0
            .iter()
            .filter_map(|(id, entry)| Some((entry.settled_at?, *id)))
            .min();
        match oldest {
            Some((_, id)) => Ok(Admission::New { replaces: Some(id) }),
            None => Err(ReportRefusal::Full),
        }
    }

    /// Takes in a report.
    pub fn insert(&mut self, id: ReportId, entry: ReportEntry) {
        self.0.insert(id, entry);
    }

    /// Forgets a report.
    pub fn remove(&mut self, id: ReportId) {
        self.0.remove(&id);
    }

    /// Records that a report was settled.
    pub fn settle(&mut self, id: ReportId, at: Timestamp) {
        if let Some(entry) = self.0.get_mut(&id) {
            entry.settled_at = Some(at);
        }
    }

    /// A report, when `reader` may know of it.
    #[must_use]
    pub fn get(&self, id: ReportId, reader: Reader) -> Option<&ReportEntry> {
        self.0.get(&id).filter(|entry| reader.sees(entry))
    }

    /// How many open reports `reader` may read.
    #[must_use]
    pub fn open(&self, reader: Reader) -> usize {
        self.0
            .values()
            .filter(|entry| entry.settled_at.is_none() && reader.sees(entry))
            .count()
    }

    /// The settled reports whose audit entries `reader` may be sent; `None`
    /// is every entry, also about reports that are gone. Of a report that is
    /// gone nobody knows any more whom it was about, so only the owner is
    /// sent its entry.
    #[must_use]
    pub fn audited_for(&self, reader: Reader) -> Option<Vec<ReportId>> {
        if reader == Reader::Owner {
            return None;
        }
        let seen = self
            .0
            .iter()
            .filter(|(_, entry)| entry.settled_at.is_some() && reader.sees(entry))
            .map(|(id, _)| *id);
        Some(seen.collect())
    }

    /// The open reports that are too many of people who are no longer
    /// members, by [`MAX_OPEN_REPORTS_OF_FORMER_MEMBERS`]: the oldest.
    pub fn too_many_of_former(&self, is_member: impl Fn(UserId) -> bool) -> Vec<ReportId> {
        let mut of_former: Vec<ReportId> = self
            .0
            .iter()
            .filter(|(_, entry)| entry.settled_at.is_none() && !is_member(entry.reporter))
            .map(|(id, _)| *id)
            .collect();
        let excess = of_former
            .len()
            .saturating_sub(MAX_OPEN_REPORTS_OF_FORMER_MEMBERS);
        of_former.truncate(excess);
        of_former
    }

    /// A page of the open or of the settled reports `reader` may read, newest
    /// first, of those made before `before`; and whether there is no older
    /// one.
    #[must_use]
    pub fn page(
        &self,
        reader: Reader,
        settled: bool,
        before: Option<ReportId>,
        limit: usize,
    ) -> (Vec<ReportId>, bool) {
        let mut found = self
            .0
            .iter()
            .rev()
            .filter(|(id, _)| before.is_none_or(|before| **id < before))
            .filter(|(_, entry)| entry.settled_at.is_some() == settled && reader.sees(entry))
            .map(|(id, _)| *id);
        let page = found.by_ref().take(limit).collect();
        (page, found.next().is_none())
    }

    /// When the next settled report has been kept for [`REPORT_RETENTION`].
    #[must_use]
    pub fn next_expiry(&self) -> Option<Timestamp> {
        self.0
            .values()
            .filter_map(|entry| entry.settled_at)
            .min()
            .map(|at| after(at, REPORT_RETENTION))
    }

    /// The settled reports whose time is over.
    #[must_use]
    pub fn expired(&self, now: Timestamp) -> Vec<ReportId> {
        self.0
            .iter()
            .filter(|(_, entry)| {
                entry
                    .settled_at
                    .is_some_and(|at| after(at, REPORT_RETENTION) <= now)
            })
            .map(|(id, _)| *id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use parties_proto::ids::EPOCH_UNIX_MS;

    use super::*;

    const ADA: UserId = UserId(1);
    const MAX: UserId = UserId(2);
    const EVE: UserId = UserId(3);
    const T0: u64 = EPOCH_UNIX_MS + 1_000_000;

    fn id_at(ms: u64, sequence: u32) -> ReportId {
        ReportId(
            TimeSortableId::from_unix_ms(ms, sequence)
                .expect("after the epoch")
                .get(),
        )
    }

    fn about(user: UserId, message: u64) -> Subject {
        Subject {
            user,
            message: (message != 0).then_some(MessageId(message)),
        }
    }

    fn open(reporter: UserId, subject: Subject) -> ReportEntry {
        ReportEntry {
            reporter,
            subject,
            settled_at: None,
        }
    }

    #[test]
    fn the_same_thing_is_reported_once_while_the_first_report_is_open() {
        let mut book = ReportBook::default();
        let id = id_at(T0, 0);
        book.insert(id, open(ADA, about(MAX, 7)));
        let now = Timestamp(T0);
        assert_eq!(book.admit(ADA, about(MAX, 7), now), Ok(Admission::Known));
        // Another message, the person themself, and another reporter are not
        // the same thing.
        let new = Ok(Admission::New { replaces: None });
        assert_eq!(book.admit(ADA, about(MAX, 8), now), new);
        assert_eq!(book.admit(ADA, about(MAX, 0), now), new);
        assert_eq!(book.admit(EVE, about(MAX, 7), now), new);
        // Nor is it once the first one was settled.
        book.settle(id, now);
        assert_eq!(book.admit(ADA, about(MAX, 7), now), new);
    }

    #[test]
    fn a_member_makes_so_many_reports_in_a_time_and_has_so_many_open() {
        let mut book = ReportBook::default();
        let mut now = T0;
        for index in 0..MAX_OPEN_REPORTS_PER_MEMBER {
            let subject = about(MAX, index as u64 + 1);
            if index > 0 && index % MAX_REPORTS_PER_WINDOW == 0 {
                assert_eq!(
                    book.admit(ADA, subject, Timestamp(now)),
                    Err(ReportRefusal::TooManyAtOnce)
                );
                // Not one of somebody else.
                assert!(book.admit(EVE, subject, Timestamp(now)).is_ok());
                now += u64::try_from(REPORT_WINDOW.as_millis()).expect("fits");
            }
            assert!(book.admit(ADA, subject, Timestamp(now)).is_ok(), "{index}");
            let id = id_at(now, u32::try_from(index).expect("fits"));
            book.insert(id, open(ADA, subject));
        }
        // However long they wait.
        let later = Timestamp(now + 365 * 86_400_000);
        assert_eq!(
            book.admit(ADA, about(MAX, 999), later),
            Err(ReportRefusal::TooManyOpen)
        );
        // The one they have is still no error.
        assert_eq!(book.admit(ADA, about(MAX, 1), later), Ok(Admission::Known));
        book.settle(id_at(T0, 0), later);
        assert!(book.admit(ADA, about(MAX, 999), later).is_ok());
    }

    #[test]
    fn a_full_book_gives_up_what_was_settled_the_longest_ago_and_then_refuses() {
        let mut book: ReportBook = (0..MAX_REPORTS)
            .map(|index| {
                let reporter = UserId(100 + index as u64 / 10);
                let id = id_at(T0, u32::try_from(index).expect("fits"));
                (id, open(reporter, about(MAX, index as u64 + 1)))
            })
            .collect();
        let now = Timestamp(T0 + 1000);
        let new = |book: &ReportBook| book.admit(ADA, about(MAX, 0), now);
        assert_eq!(new(&book), Err(ReportRefusal::Full));
        // The order of settling counts, not the one of making.
        book.settle(id_at(T0, 5), Timestamp(T0 + 9));
        book.settle(id_at(T0, 900), Timestamp(T0 + 3));
        let replaces = |id| Ok(Admission::New { replaces: Some(id) });
        assert_eq!(new(&book), replaces(id_at(T0, 900)));
        book.remove(id_at(T0, 900));
        book.insert(id_at(T0 + 1000, 0), open(ADA, about(MAX, 0)));
        assert_eq!(book.admit(ADA, about(EVE, 0), now), replaces(id_at(T0, 5)));
        book.remove(id_at(T0, 5));
        book.insert(id_at(T0 + 1000, 1), open(ADA, about(EVE, 0)));
        assert_eq!(
            book.admit(EVE, about(MAX, 0), now),
            Err(ReportRefusal::Full)
        );
    }

    #[test]
    fn a_report_does_not_exist_for_whom_it_is_about_unless_they_own_the_server() {
        let mut book = ReportBook::default();
        let (first, second) = (id_at(T0, 0), id_at(T0, 1));
        book.insert(first, open(ADA, about(MAX, 7)));
        book.insert(second, open(ADA, about(EVE, 0)));
        let max = Reader::Member(MAX);
        assert_eq!(book.open(max), 1);
        assert_eq!(book.open(Reader::Owner), 2);
        assert_eq!(book.page(max, false, None, 10), (vec![second], true));
        assert_eq!(book.get(first, max), None);
        assert!(book.get(first, Reader::Owner).is_some());
        assert_eq!(book.audited_for(max), Some(Vec::new()), "none is settled");
        book.settle(first, Timestamp(T0));
        book.settle(second, Timestamp(T0));
        assert_eq!(book.page(max, true, None, 10), (vec![second], true));
        assert_eq!(book.audited_for(max), Some(vec![second]));
        assert_eq!(book.audited_for(Reader::Owner), None);
    }

    #[test]
    fn the_oldest_open_reports_of_former_members_are_too_many() {
        let id = |index| id_at(T0, u32::try_from(index).expect("fits"));
        let mut book: ReportBook = (0..MAX_OPEN_REPORTS_OF_FORMER_MEMBERS + 3)
            .map(|index| (id(index), open(EVE, about(MAX, index as u64 + 1))))
            .collect();
        // One of a member, older than the rest, does not count and stays.
        book.insert(id_at(T0 - 1000, 0), open(ADA, about(MAX, 0)));
        let is_member = |user| user != EVE;
        assert_eq!(book.too_many_of_former(|_| true), []);
        assert_eq!(book.too_many_of_former(is_member), [id(0), id(1), id(2)]);
        // Nor does a settled one.
        book.settle(id(1), Timestamp(T0));
        assert_eq!(book.too_many_of_former(is_member), [id(0), id(2)]);
        book.remove(id(0));
        book.remove(id(2));
        assert_eq!(book.too_many_of_former(is_member), []);
    }

    #[test]
    fn pages_go_from_the_newest_to_the_oldest_and_say_when_they_end() {
        let ids: Vec<ReportId> = (0..5).map(|index| id_at(T0, index)).collect();
        let mut book: ReportBook = ids
            .iter()
            .zip(1..)
            .map(|(id, message)| (*id, open(ADA, about(MAX, message))))
            .collect();
        book.settle(ids[2], Timestamp(T0));
        let page = |before, limit| book.page(Reader::Owner, false, before, limit);
        assert_eq!(page(None, 2), (vec![ids[4], ids[3]], false));
        assert_eq!(page(Some(ids[3]), 2), (vec![ids[1], ids[0]], true));
        assert_eq!(page(Some(ids[0]), 2), (Vec::new(), true));
        assert_eq!(
            book.page(Reader::Owner, true, None, 2),
            (vec![ids[2]], true)
        );
    }

    #[test]
    fn a_settled_report_goes_after_its_time_and_an_open_one_never() {
        let mut book = ReportBook::default();
        let (first, second) = (id_at(T0, 0), id_at(T0, 1));
        book.insert(first, open(ADA, about(MAX, 7)));
        book.insert(second, open(ADA, about(MAX, 8)));
        assert_eq!(book.next_expiry(), None);
        book.settle(first, Timestamp(T0 + 5));
        let kept = u64::try_from(REPORT_RETENTION.as_millis()).expect("fits");
        let end = Timestamp(T0 + 5 + kept);
        assert_eq!(book.next_expiry(), Some(end));
        assert_eq!(book.expired(Timestamp(end.0 - 1)), []);
        assert_eq!(book.expired(end), [first]);
        assert_eq!(book.expired(Timestamp(u64::MAX)), [first]);
    }
}
