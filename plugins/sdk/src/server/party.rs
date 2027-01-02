//! What a server part can ask and do.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use parties_proto::limits::{MAX_ACTIVITY_STATUS_CHARS, MAX_PLUGIN_ANSWER_CHARS};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::alarms::{Alarms, TooManyAlarms};
use super::files::{self, FileError};
use super::{
    Activity, Channel, Outside, PictureError, PostError, Right, RoleAnswer, ServerPart, StartError,
    Value, View,
};
use crate::message::{SendError, Talk, write};
use crate::text::{Text, Timed, mend, mend_time};
use crate::wit::server::parties::plugin::activities::Status;
use crate::wit::server::parties::plugin::views;
use crate::{ActivityId, ChannelId, Member, MemberId, ViewId};

/// The most bytes of a message to a page.
pub const MAX_MESSAGE_LEN: usize = 64 * 1024;

type FromServer<S> = <<S as ServerPart>::Talk as Talk>::FromServer;
type Id = u64;

/// The party, as the server part of a plugin reaches it. A channel the plugin
/// is not on for does not exist here.
pub struct Party<S: ServerPart> {
    pub(super) outside: Outside,
    pub(super) alarms: Alarms<S::Alarm>,
    /// Those the server told of, as the next one.
    pub(super) activities: BTreeMap<ActivityId, Activity>,
    pub(super) views: BTreeMap<ViewId, View>,
}

impl<S: ServerPart> Party<S> {
    pub(super) fn new(outside: Outside) -> Self {
        Self {
            outside,
            alarms: Alarms::new(),
            activities: BTreeMap::new(),
            views: BTreeMap::new(),
        }
    }

    /// Milliseconds since the Unix epoch, as everybody in the party has them:
    /// the clock of alarms, of [`timed`](crate::text::timed) and of the clocks
    /// on a page.
    #[must_use]
    pub fn now(&self) -> u64 {
        self.outside.now()
    }

    // Time.

    /// Asks for [`Event::Alarm`](super::Event::Alarm) at this moment, or soon
    /// when it has passed. The same alarm again moves it. A run that ends takes
    /// its alarms with it: keep the moment, and ask again in the next one.
    ///
    /// # Errors
    ///
    /// When there are [`MAX_ALARMS`](super::MAX_ALARMS) others.
    pub fn wake_at(&mut self, alarm: S::Alarm, at_ms: u64) -> Result<(), TooManyAlarms> {
        self.alarms.set(alarm, at_ms)
    }

    /// Takes an alarm back, and says whether it was there.
    pub fn forget(&mut self, alarm: &S::Alarm) -> bool {
        self.alarms.forget(alarm)
    }

    // Activities and their pages.

    /// The activities there are.
    pub fn activities(&self) -> impl Iterator<Item = &Activity> {
        self.activities.values()
    }

    /// One of them.
    #[must_use]
    pub fn activity(&self, id: ActivityId) -> Option<&Activity> {
        self.activities.get(&id)
    }

    /// The open pages of an activity. A member may have several. They are
    /// copies, so that something can be sent to each.
    #[must_use]
    pub fn views_of(&self, activity: ActivityId) -> Vec<View> {
        let views = self.views.values();
        let of_it = views.filter(|view| view.activity == activity);
        of_it.cloned().collect()
    }

    /// Says something to one page: what only its member may know.
    ///
    /// # Errors
    ///
    /// A [`SendError`]. That the page is closed is none that matters: its
    /// [`ViewClosed`](super::Event::ViewClosed) is on the way.
    pub fn send(&self, view: ViewId, message: &FromServer<S>) -> Result<(), SendError> {
        let data = write(message, MAX_MESSAGE_LEN)?;
        self.outside.send(view, &data).map_err(refused)
    }

    /// Says the same to every page of an activity.
    ///
    /// # Errors
    ///
    /// A [`SendError`].
    pub fn send_all(&self, activity: ActivityId, message: &FromServer<S>) -> Result<(), SendError> {
        let data = write(message, MAX_MESSAGE_LEN)?;
        self.outside.send_all(activity, &data).map_err(refused)
    }

    /// Gives the pages of an activity a picture to show
    /// ([`given`](crate::client::build::given)): a PNG, JPEG or WebP of
    /// 512 KiB and 1024 by 1024 pixels at most.
    ///
    /// # Errors
    ///
    /// When it is no such picture, or there are too many.
    pub fn set_picture(
        &self,
        activity: ActivityId,
        name: &str,
        picture: &[u8],
    ) -> Result<(), PictureError> {
        self.outside.set_picture(activity, name, picture)
    }

    /// Takes a picture away.
    pub fn remove_picture(&self, activity: ActivityId, name: &str) {
        // An empty one removes it. A name there cannot be has none.
        let _ = self.outside.set_picture(activity, name, &[]);
    }

    /// Starts an activity for a member who asked for one, as with a command. In
    /// a voice channel only somebody who is there can have one.
    /// [`ActivityStarted`](super::Event::ActivityStarted) comes as well.
    ///
    /// # Errors
    ///
    /// Why the server does not.
    pub fn start_activity(
        &self,
        channel: ChannelId,
        by: MemberId,
    ) -> Result<ActivityId, StartError> {
        self.outside.start_activity(channel, by)
    }

    /// Ends an activity.
    pub fn end_activity(&self, activity: ActivityId) {
        self.outside.end_activity(activity);
    }

    /// The line everybody sees under the channel, in 128 characters, and how
    /// far something is. One a second is shown, the last one.
    pub fn set_status(&self, activity: ActivityId, text: impl Into<Text>, progress: Option<Timed>) {
        let (mut text, mut progress) = (text.into(), progress);
        mend(&mut text, MAX_ACTIVITY_STATUS_CHARS);
        if let Some(progress) = &mut progress {
            mend_time(progress);
        }
        let status = Status { text, progress };
        self.outside.set_status(activity, Some(&status));
    }

    /// Takes the line away.
    pub fn clear_status(&self, activity: ActivityId) {
        self.outside.set_status(activity, None);
    }

    // Members, channels and settings.

    /// Those of these who are members of the party still.
    #[must_use]
    pub fn members(&self, ids: &[MemberId]) -> Vec<Member> {
        self.outside.members(ids)
    }

    /// The channels the plugin is on for.
    #[must_use]
    pub fn channels(&self) -> Vec<Channel> {
        self.outside.channels()
    }

    /// Who is in a voice channel now.
    #[must_use]
    pub fn in_voice(&self, channel: ChannelId) -> Vec<Member> {
        self.outside.in_voice(channel)
    }

    /// Whether a member may do this in a channel.
    #[must_use]
    pub fn allowed(&self, member: MemberId, channel: ChannelId, right: Right) -> bool {
        self.outside.allowed(member, channel, right)
    }

    /// Whether a member has one of the roles a setting of the kind `roles`
    /// names.
    #[must_use]
    pub fn has_role_of(&self, member: MemberId, setting: &str) -> RoleAnswer {
        self.outside.has_role_of(member, setting)
    }

    /// What the owner of the party set, or the default of `plugin.toml`.
    #[must_use]
    pub fn setting(&self, key: &str) -> Option<Value> {
        self.outside.setting(key)
    }

    /// Answers a [`Command`](super::Command), in 1,000 characters. Only who gave
    /// it sees the answer. False when it came too late, after ten seconds, or was
    /// there already.
    pub fn answer(&self, command: Id, answer: Result<Text, Text>) -> bool {
        let mut answer = answer;
        let (Ok(text) | Err(text)) = &mut answer;
        mend(text, MAX_PLUGIN_ANSWER_CHARS);
        self.outside.answer(command, answer)
    }

    /// Writes a message into a channel, in the name of the plugin, with the
    /// capability `chat-post`. Its number is for [`delete`](Self::delete).
    ///
    /// # Errors
    ///
    /// Why the server does not.
    pub async fn post(&self, channel: ChannelId, text: &str) -> Result<Id, PostError> {
        self.outside.post(channel, text).await
    }

    /// Takes back a message of the plugin.
    ///
    /// # Errors
    ///
    /// Why the server does not.
    pub async fn delete(&self, message: Id) -> Result<(), PostError> {
        self.outside.delete(message).await
    }

    // What is kept, and chance.

    /// Keeps a value in the folder of the plugin, in a file of this name. It
    /// is written whole or not at all: after a fault, a full disk or a loss of
    /// power either the old value is there or the new one.
    ///
    /// A name is one of a file and no path: up to
    /// [`MAX_FILE_NAME_LEN`](super::MAX_FILE_NAME_LEN) letters from a to z,
    /// digits, `-`, `_` and `.`. Large and small letters are the same for some
    /// systems. `.new` cannot be at its end, for so the next value is called
    /// until it is whole.
    ///
    /// # Errors
    ///
    /// A [`FileError`]; the old value is still there. One of them is that the
    /// value could not be read back.
    pub fn save<T: Serialize + DeserializeOwned>(
        &self,
        name: &str,
        value: &T,
    ) -> Result<(), FileError> {
        files::save(&files::place_of(&self.folder(), name)?, value)
    }

    /// Reads a value back. None when none was kept under this name.
    ///
    /// # Errors
    ///
    /// A [`FileError`], for a damaged file too. It is not removed: what to do
    /// about it is for the plugin to say.
    pub fn load<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>, FileError> {
        files::load(&files::place_of(&self.folder(), name)?)
    }

    /// The folder of the plugin, for what `std::fs` does better. In a test it
    /// is a folder of the test.
    #[must_use]
    pub fn folder(&self) -> PathBuf {
        Path::new(self.outside.folder()).to_owned()
    }

    /// Fills this with random numbers of the system, good enough to shuffle
    /// cards with. In a test they are the same in every run.
    pub fn fill_random(&self, bytes: &mut [u8]) {
        self.outside.fill_random(bytes);
    }
}

impl Value {
    /// The number of a setting of the kind `number`.
    #[must_use]
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    /// The text of a `text`, a `secret` or a `choice`.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) | Self::Choice(text) => Some(text),
            _ => None,
        }
    }

    /// Whether a `toggle` is on.
    #[must_use]
    pub fn is_on(&self) -> Option<bool> {
        match self {
            Self::Toggle(is_on) => Some(*is_on),
            _ => None,
        }
    }
}

fn refused(error: views::SendError) -> SendError {
    match error {
        views::SendError::Closed => SendError::Closed,
        // The same number as here; the server has the last word.
        views::SendError::TooLong => SendError::TooLong {
            len: MAX_MESSAGE_LEN,
            most: MAX_MESSAGE_LEN,
        },
    }
}
