//! The menus of the activities, what the user asked for there until the party
//! answered, and the page that is open.
//!
//! A start is known by a number: an answer that comes late is about the start
//! it answers, and not about the next one of the same plugin. It ends with its
//! activity, with the answer or with its session, whichever is first, so that
//! nothing starts for ever. One that failed is kept for its row: it goes with
//! the menu that says it, and as soon as it is not so any more.

use crate::live::limits::{MAX_ENDING_ACTIVITIES, MAX_STARTING_ACTIVITIES};
use crate::live::source::SessionKey;

use super::activity_page::PageView;
use crate::model::{ActivityRef, PageNumber};

/// Which start it is, of all the window asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartNumber(u64);

/// Where an activity of which plugin is to start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartPlace<'a> {
    pub session: SessionKey,
    pub room: u64,
    pub plugin: &'a str,
}

/// A start the party was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityStart {
    number: StartNumber,
    session: SessionKey,
    room: u64,
    plugin: String,
    /// What ran there before, by id: none of these is the one that starts.
    before: Vec<u64>,
    /// What the middle of the room showed then.
    from: RoomShows,
    failed: Option<StartFailure>,
}

/// What the middle of the room shows, by what the user did last: whether they
/// opened anything there since.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomShows {
    /// The canvas of the streams.
    pub canvas: u64,
    /// The page of an activity.
    pub page: u64,
}

/// That an activity did not start, as its row says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartFailure {
    /// Why.
    pub words: String,
    /// What ran in the party then, by id, if there was no room for one more:
    /// there may be as soon as one of these ends.
    pub took_room: Vec<u64>,
    /// When it is over by itself, where the words say that it will be.
    pub until_ms: Option<i64>,
}

impl ActivityStart {
    pub fn place(&self) -> StartPlace<'_> {
        StartPlace {
            session: self.session,
            room: self.room,
            plugin: &self.plugin,
        }
    }

    /// Whether an activity was there when this one was asked for.
    pub fn is_known(&self, activity: u64) -> bool {
        self.before.contains(&activity)
    }

    /// What the middle of the room showed when it was asked for.
    pub const fn from(&self) -> RoomShows {
        self.from
    }

    /// Why it failed; `None` while it is under way.
    pub fn failed(&self) -> Option<&StartFailure> {
        self.failed.as_ref()
    }
}

/// Why nothing was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotAsked {
    /// It was asked for already.
    UnderWay,
    /// As much is under way as the window follows.
    TooMany,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActivitiesView {
    /// The voice channel whose menu "Activities" is open: its party and its id.
    pub menu: Option<(u64, u64)>,
    /// The activity whose line has its menu open.
    pub line_menu: Option<ActivityRef>,
    /// The page whose bar has its menu open.
    pub page_menu: Option<PageNumber>,
    pub pages: PageView,
    /// At most one for a place. Those under way have a bound of their own, and
    /// those that failed are of the plugins in one menu.
    starts: Vec<ActivityStart>,
    /// Activities the party was asked to end.
    ends: Vec<(SessionKey, u64)>,
    /// The number of the last start.
    last: u64,
}

impl ActivitiesView {
    pub fn close_menus(&mut self) {
        self.menu = None;
        self.line_menu = None;
        self.page_menu = None;
        self.starts.retain(|start| start.failed.is_none());
    }

    /// The start under way or failed in a place.
    pub fn start_of(&self, place: StartPlace<'_>) -> Option<&ActivityStart> {
        self.starts.iter().find(|start| start.place() == place)
    }

    /// The user asked for a start, where the activities `before` run already and
    /// the middle of the room shows `from`.
    pub fn begin(
        &mut self,
        place: StartPlace<'_>,
        (before, from): (Vec<u64>, RoomShows),
    ) -> Result<StartNumber, NotAsked> {
        if self
            .start_of(place)
            .is_some_and(|start| start.failed.is_none())
        {
            return Err(NotAsked::UnderWay);
        }
        self.starts.retain(|start| start.place() != place);
        let under_way = self.starts.iter().filter(|start| start.failed.is_none());
        if under_way.count() >= MAX_STARTING_ACTIVITIES {
            return Err(NotAsked::TooMany);
        }
        self.last = self.last.wrapping_add(1);
        let number = StartNumber(self.last);
        self.starts.push(ActivityStart {
            number,
            session: place.session,
            room: place.room,
            plugin: place.plugin.to_owned(),
            before,
            from,
            failed: None,
        });
        Ok(number)
    }

    /// A start is over. Whether anybody still waited for it.
    pub fn end_start(&mut self, number: StartNumber) -> bool {
        let count = self.starts.len();
        self.starts.retain(|start| start.number != number);
        self.starts.len() < count
    }

    /// A start failed, which its row says from now on.
    pub fn start_failed(&mut self, number: StartNumber, failure: StartFailure) {
        let mut starts = self.starts.iter_mut();
        if let Some(start) = starts.find(|start| start.number == number) {
            start.failed = Some(failure);
        }
    }

    /// When time next ends what the row of a failed start says, or the wait for
    /// the user in the channel of a page.
    pub fn next_due(&self) -> Option<i64> {
        let failed = self.starts.iter().filter_map(ActivityStart::failed);
        let waits = self.pages.ahead.and_then(|ahead| ahead.until_ms);
        (failed.filter_map(|failure| failure.until_ms))
            .chain(waits)
            .min()
    }

    /// Lets go of the starts nobody waits for any more.
    pub fn keep_starts(&mut self, keeps: impl FnMut(&ActivityStart) -> bool) {
        self.starts.retain(keeps);
    }

    /// The user asked for the end of an activity.
    pub fn begin_end(&mut self, session: SessionKey, activity: u64) -> Result<(), NotAsked> {
        if self.ends.contains(&(session, activity)) {
            return Err(NotAsked::UnderWay);
        }
        if self.ends.len() >= MAX_ENDING_ACTIVITIES {
            return Err(NotAsked::TooMany);
        }
        self.ends.push((session, activity));
        Ok(())
    }

    /// The party answered, or was not asked. Whether anybody still waited.
    pub fn end_answered(&mut self, session: SessionKey, activity: u64) -> bool {
        let count = self.ends.len();
        self.ends.retain(|end| *end != (session, activity));
        self.ends.len() < count
    }

    /// Lets go of what was asked of sessions that are gone.
    pub fn keep_ends(&mut self, is_there: impl Fn(SessionKey) -> bool) {
        self.ends.retain(|(session, _)| is_there(*session));
    }
}
