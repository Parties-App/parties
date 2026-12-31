//! The activities of a plugin and their pages, and the rules for what the
//! plugin shows there. It takes the time as an argument.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use parties_plugin_api::limits::MAX_ACTIVITIES;
use parties_proto::picture;
use parties_proto::plugins::page::check_picture_name;
use parties_proto::prost::Message as _;

use crate::bucket::Bucket;
use crate::limits::{
    MAX_PAGE_PICTURE_LEN, MAX_PAGE_PICTURES, MAX_PICTURE_SIDE, MAX_PICTURES_LEN, PICTURES_A_SECOND,
    PICTURES_AT_ONCE, STATUS_EVERY, STATUS_LEN_A_SECOND, STATUS_LEN_AT_ONCE, STATUS_OVERHEAD,
};
use crate::memory::Memory;
use crate::world::{ActivityId, ActivityStatus, ViewId};

/// Why a picture is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PictureRefused {
    /// It breaks a rule for one picture.
    Invalid,
    /// There are too many, or they come too fast.
    TooMany,
}

/// What runs on it now.
#[derive(Debug)]
pub(crate) struct Stage {
    activities: BTreeMap<ActivityId, OnStage>,
    /// The bytes of all pictures.
    pictures: usize,
    pace: Bucket,
    memory: Arc<Memory>,
    /// The bytes of status lines it may show.
    lines: Bucket,
    /// Given to the next line that begins to wait.
    next_turn: u64,
}

#[derive(Debug, Default)]
struct OnStage {
    views: BTreeSet<ViewId>,
    pictures: BTreeMap<String, usize>,
    /// When its status line changed last.
    shown_at: Option<Instant>,
    /// The line to show next.
    next_line: Option<Waiting>,
}

/// A line that is to be shown.
#[derive(Debug)]
struct Waiting {
    /// Its place among those of the other activities. Another line in its
    /// place keeps it, so that every activity has its turn.
    turn: u64,
    /// None takes away the one that is there.
    line: Option<ActivityStatus>,
}

impl Stage {
    pub(crate) fn new(memory: Arc<Memory>, now: Instant) -> Self {
        let pace = Bucket::new(
            f64::from(PICTURES_A_SECOND),
            f64::from(PICTURES_AT_ONCE),
            now,
        );
        let lines = Bucket::new(
            f64::from(STATUS_LEN_A_SECOND),
            f64::from(STATUS_LEN_AT_ONCE),
            now,
        );
        Self {
            activities: BTreeMap::new(),
            pictures: 0,
            pace,
            memory,
            lines,
            next_turn: 0,
        }
    }

    /// Whether there is room for another activity, and it is a new one.
    pub(crate) fn start(&mut self, id: ActivityId) -> bool {
        let known = self.activities.contains_key(&id);
        if known || self.activities.len() >= MAX_ACTIVITIES as usize {
            return false;
        }
        self.activities.insert(id, OnStage::default());
        true
    }

    /// Ends an activity and answers which pages were open. None if it does
    /// not run.
    pub(crate) fn end(&mut self, id: ActivityId) -> Option<BTreeSet<ViewId>> {
        let activity = self.activities.remove(&id)?;
        self.release(activity.pictures.values().sum());
        Some(activity.views)
    }

    pub(crate) fn has(&self, id: ActivityId) -> bool {
        self.activities.contains_key(&id)
    }

    /// Opens a page of a running activity.
    pub(crate) fn open(&mut self, view: ViewId, activity: ActivityId) -> bool {
        let activity = self.activities.get_mut(&activity);
        activity.is_some_and(|activity| activity.views.insert(view))
    }

    pub(crate) fn close(&mut self, view: ViewId) {
        for activity in self.activities.values_mut() {
            activity.views.remove(&view);
        }
    }

    pub(crate) fn is_open(&self, view: ViewId) -> bool {
        self.activity_of(view).is_some()
    }

    /// The activity an open page belongs to.
    pub(crate) fn activity_of(&self, view: ViewId) -> Option<ActivityId> {
        let mut activities = self.activities.iter();
        let found = activities.find(|(_, activity)| activity.views.contains(&view));
        found.map(|(id, _)| *id)
    }

    /// The open pages of a running activity.
    pub(crate) fn views(&self, id: ActivityId) -> Option<Vec<ViewId>> {
        let activity = self.activities.get(&id)?;
        Some(activity.views.iter().copied().collect())
    }

    /// The status line the activity is to have.
    pub(crate) fn set_status(&mut self, id: ActivityId, line: Option<ActivityStatus>) {
        let Some(activity) = self.activities.get_mut(&id) else {
            return;
        };
        let turn = activity.next_line.as_ref().map(|waiting| waiting.turn);
        let turn = turn.unwrap_or_else(|| {
            self.next_turn += 1;
            self.next_turn
        });
        activity.next_line = Some(Waiting { turn, line });
    }

    /// When the next line is to be shown, for one who has taken those that are
    /// [`due`](Self::due).
    pub(crate) fn next_status_at(&self, now: Instant) -> Option<Instant> {
        if let Some((_, waiting)) = self.next_in_turn(now) {
            return Some(now + self.lines.until(cost(waiting)));
        }
        let waiting = self.activities.values();
        let waiting = waiting.filter(|activity| activity.next_line.is_some());
        waiting.map(|activity| activity.free_at(now)).min()
    }

    /// The lines whose time has come, as far as the plugin may show them now.
    pub(crate) fn due(&mut self, now: Instant) -> Vec<(ActivityId, Option<ActivityStatus>)> {
        let mut due = Vec::new();
        while let Some((id, waiting)) = self.next_in_turn(now) {
            let cost = cost(waiting);
            if self.lines.saved(now) < cost {
                break;
            }
            self.lines.take(cost);
            if let Some(activity) = self.activities.get_mut(&id) {
                activity.shown_at = Some(now);
                due.extend(activity.next_line.take().map(|waiting| (id, waiting.line)));
            }
        }
        due
    }

    /// The line that waits longest of those that may be shown, as far as their
    /// own activities are concerned.
    fn next_in_turn(&self, now: Instant) -> Option<(ActivityId, &Waiting)> {
        let free = self.activities.iter();
        let free = free.filter(|(_, activity)| activity.free_at(now) <= now);
        let waiting = free.filter_map(|(id, activity)| Some((*id, activity.next_line.as_ref()?)));
        waiting.min_by_key(|(_, waiting)| waiting.turn)
    }

    /// Checks a picture for a running activity and counts it. An empty one
    /// removes what had the name.
    pub(crate) fn set_picture(
        &mut self,
        id: ActivityId,
        name: &str,
        data: &[u8],
        now: Instant,
    ) -> Result<(), PictureRefused> {
        if self.pace.saved(now) < 1.0 {
            return Err(PictureRefused::TooMany);
        }
        self.pace.take(1.0);
        let Some(activity) = self.activities.get_mut(&id) else {
            return Err(PictureRefused::Invalid);
        };
        let before = activity.pictures.get(name).copied();
        if data.is_empty() {
            activity.pictures.remove(name);
            self.release(before.unwrap_or(0));
            return Ok(());
        }
        if check_picture_name(name).is_err()
            || data.len() > MAX_PAGE_PICTURE_LEN
            || !has_allowed_size(data)
        {
            return Err(PictureRefused::Invalid);
        }
        let is_new = before.is_none();
        let after = self.pictures - before.unwrap_or(0) + data.len();
        let too_many = is_new && activity.pictures.len() >= MAX_PAGE_PICTURES;
        if too_many || after > MAX_PICTURES_LEN {
            return Err(PictureRefused::TooMany);
        }
        if !self.memory.take(data.len()) {
            return Err(PictureRefused::TooMany);
        }
        activity.pictures.insert(name.to_owned(), data.len());
        self.pictures += data.len();
        self.release(before.unwrap_or(0));
        Ok(())
    }

    fn release(&mut self, bytes: usize) {
        self.pictures -= bytes;
        self.memory.give_back(bytes);
    }
}

impl OnStage {
    fn free_at(&self, now: Instant) -> Instant {
        self.shown_at.map_or(now, |shown| shown + STATUS_EVERY)
    }
}

/// What a line takes of what the plugin may show.
fn cost(waiting: &Waiting) -> f64 {
    let line = waiting.line.as_ref();
    let len = line.map_or(0, ActivityStatus::encoded_len);
    let len = u32::try_from(len).unwrap_or(u32::MAX);
    f64::from(len) + f64::from(STATUS_OVERHEAD)
}

fn has_allowed_size(data: &[u8]) -> bool {
    let size = picture::png_size(data)
        .or_else(|| picture::webp_size(data))
        .or_else(|| picture::jpeg_size(data));
    let allowed = 1..=MAX_PICTURE_SIDE;
    size.is_some_and(|(width, height)| allowed.contains(&width) && allowed.contains(&height))
}

#[cfg(test)]
mod tests;
