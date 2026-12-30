//! The activities of a plugin and their pages, and the rules for what the
//! plugin shows there. It takes the time as an argument.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use parties_plugin_api::limits::{MAX_ACTIVITIES, MAX_TEXT_KEY_LEN};
use parties_proto::picture;

use crate::bucket::Bucket;
use crate::limits::{
    MAX_PICTURE_LEN, MAX_PICTURE_NAME, MAX_PICTURE_SIDE, MAX_PICTURES, MAX_PICTURES_LEN,
    MAX_STATUS_CHARS, MAX_TEXT_ARGUMENTS, PICTURES_A_SECOND, PICTURES_AT_ONCE, STATUS_EVERY,
};
use crate::memory::Memory;
use crate::world::{ActivityId, ArgumentValue, Status, Text, ViewId};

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
}

#[derive(Debug, Default)]
struct OnStage {
    views: BTreeSet<ViewId>,
    pictures: BTreeMap<String, usize>,
    /// When its status line changed last.
    shown_at: Option<Instant>,
    /// The line to show next.
    next_line: Option<Option<Status>>,
}

impl Stage {
    pub(crate) fn new(memory: Arc<Memory>, now: Instant) -> Self {
        let pace = Bucket::new(
            f64::from(PICTURES_A_SECOND),
            f64::from(PICTURES_AT_ONCE),
            now,
        );
        Self {
            activities: BTreeMap::new(),
            pictures: 0,
            pace,
            memory,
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
    pub(crate) fn set_status(&mut self, id: ActivityId, status: Option<Status>) {
        if let Some(activity) = self.activities.get_mut(&id) {
            activity.next_line = Some(status);
        }
    }

    /// When the next line is to be shown.
    pub(crate) fn next_status_at(&self, now: Instant) -> Option<Instant> {
        let waiting = self.activities.values();
        let waiting = waiting.filter(|activity| activity.next_line.is_some());
        waiting.map(|activity| activity.free_at(now)).min()
    }

    /// The lines whose time has come.
    pub(crate) fn due(&mut self, now: Instant) -> Vec<(ActivityId, Option<Status>)> {
        let mut due = Vec::new();
        for (id, activity) in &mut self.activities {
            if activity.free_at(now) > now {
                continue;
            }
            if let Some(status) = activity.next_line.take() {
                activity.shown_at = Some(now);
                due.push((*id, status));
            }
        }
        due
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
        let named = (1..=MAX_PICTURE_NAME).contains(&name.chars().count());
        if !named || data.len() > MAX_PICTURE_LEN || !has_allowed_size(data) {
            return Err(PictureRefused::Invalid);
        }
        let is_new = before.is_none();
        let after = self.pictures - before.unwrap_or(0) + data.len();
        let too_many = is_new && activity.pictures.len() >= MAX_PICTURES;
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

fn has_allowed_size(data: &[u8]) -> bool {
    let size = picture::png_size(data)
        .or_else(|| picture::webp_size(data))
        .or_else(|| picture::jpeg_size(data));
    let allowed = 1..=MAX_PICTURE_SIDE;
    size.is_some_and(|(width, height)| allowed.contains(&width) && allowed.contains(&height))
}

/// What is wrong with a status line. How long a message of the plugin gets is
/// known to the client alone, which formats and cuts it; here its parts are
/// held to the same length.
pub(crate) fn status_fault(status: &Status) -> Option<&'static str> {
    text_fault(&status.text, MAX_STATUS_CHARS)
}

/// What is wrong with a text that has `most` characters at most, as has every
/// argument of a message.
pub(crate) fn text_fault(text: &Text, most: usize) -> Option<&'static str> {
    let too_long = |text: &str, most: usize| text.chars().count() > most;
    match text {
        Text::Plain(text) if too_long(text, most) => Some("its text is too long"),
        Text::Plain(_) => None,
        Text::Message(message) => {
            if too_long(&message.id, MAX_TEXT_KEY_LEN) {
                return Some("the name of its message is too long");
            }
            if message.arguments.len() > MAX_TEXT_ARGUMENTS {
                return Some("it has too many arguments");
            }
            let long = message.arguments.iter().any(|argument| {
                let value = match &argument.value {
                    ArgumentValue::Text(text) => text.as_str(),
                    _ => "",
                };
                too_long(&argument.name, MAX_TEXT_KEY_LEN) || too_long(value, most)
            });
            long.then_some("an argument is too long")
        }
    }
}

#[cfg(test)]
mod tests;
