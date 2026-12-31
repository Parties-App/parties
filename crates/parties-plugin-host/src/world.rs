//! What a plugin can ask about the party, and what it can do in it.

use async_trait::async_trait;

pub use crate::bindings::server::parties::plugin::activities::StartError;
pub use crate::bindings::server::parties::plugin::audio::{Layout, PlayError};
pub use crate::bindings::server::parties::plugin::chat::PostError;
pub use crate::bindings::server::parties::plugin::events::{
    Activity, ChatMessage, Command, CommandId, EndReason, Event, Presence, SoundEnd, SoundId, View,
    ViewMessage,
};
pub use crate::bindings::server::parties::plugin::party::{Channel, Right, RoleAnswer};
pub use crate::bindings::server::parties::plugin::settings::Value;
pub use crate::bindings::types::{ActivityId, ChannelId, Member, MemberId, ViewId};
pub use parties_proto::v2::{ActivityStatus, PluginText};

use crate::queues::Credit;

/// Somebody came into a voice channel, or left it.
#[derive(Clone, Debug, PartialEq)]
pub enum Passage {
    /// They came.
    Joined(Presence),
    /// They left.
    Left(Presence),
}

/// A sound that is about to begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewSound {
    /// Whose room is to hear it.
    pub activity: ActivityId,
    /// Its number, which no other sound of this run has.
    pub id: SoundId,
    /// Whether its frames have one channel or two.
    pub layout: Layout,
}

/// The server, as one plugin sees it. The rules of the interface that need
/// nothing but the plugin itself are kept before anything of this is called;
/// who may do what, and which channels the plugin is on for, is known here.
///
/// The functions are called on the thread of the plugin. Its code stands still
/// until they answer, so that a slow one costs nobody but the plugin.
#[async_trait]
pub trait World: Send + Sync + 'static {
    /// Those of these who are members of the party. None is asked for twice.
    async fn members(&self, ids: Vec<MemberId>) -> Vec<Member>;
    /// The channels the plugin is on for.
    async fn channels(&self) -> Vec<Channel>;
    /// Who is in this voice channel. Nobody where the plugin is not on.
    async fn in_voice(&self, channel: ChannelId) -> Vec<Member>;
    /// Whether the member has the right in this channel.
    async fn allowed(&self, member: MemberId, channel: ChannelId, right: Right) -> bool;
    /// Whether the member has one of the roles of this setting, which is one
    /// of the kind `roles`.
    async fn has_role_of(&self, member: MemberId, setting: &str) -> RoleAnswer;
    /// What the owner gave for this setting of the manifest, never for one of
    /// the kind `roles`. None when they gave nothing.
    async fn setting(&self, key: &str) -> Option<Value>;
    /// Starts an activity for a member. The caller of the run is told of it
    /// with [`Line::activity_started`](crate::Line::activity_started) before
    /// this answers, so that the plugin can use it at once.
    async fn start_activity(
        &self,
        channel: ChannelId,
        by: MemberId,
    ) -> Result<ActivityId, StartError>;
    /// The new status line of a running activity, which keeps the rules of
    /// [`check_status`](parties_proto::plugins::check_status). It comes at most
    /// once a second for each, and all of them together are held to
    /// [`STATUS_LEN_A_SECOND`](crate::limits::STATUS_LEN_A_SECOND).
    async fn set_status(&self, activity: ActivityId, status: Option<ActivityStatus>);
    /// Ends a running activity of the plugin.
    async fn end_activity(&self, activity: ActivityId);
    /// A message of 64 KiB at most to these open pages.
    async fn send(&self, views: Vec<ViewId>, data: Vec<u8>);
    /// A checked picture for the pages of an activity; none removes it.
    async fn set_picture(&self, activity: ActivityId, name: String, data: Option<Vec<u8>>);
    /// The clock of the party, in milliseconds since the Unix epoch.
    fn now_ms(&self) -> u64;
    /// The plugin took a message of a page, whose client may send as much
    /// again. This must not wait.
    fn taken(&self, credit: Credit);
    /// What became of a command, once for each that
    /// [`Line::command`](crate::Line::command) took: the answer, or none when
    /// the plugin had none in ten seconds or ended before. An answer that is an
    /// error says why the command did not work. Its text keeps the rules of
    /// [`check_answer_text`](parties_proto::plugins::check_answer_text). This
    /// must not wait.
    fn command_answered(&self, command: CommandId, answer: Option<Result<PluginText, PluginText>>);
    /// Writes into a channel in the name of the plugin, and answers with the
    /// number of the message. The text has as many characters as any server
    /// may allow, and is not empty.
    async fn post(&self, channel: ChannelId, text: String) -> Result<u64, PostError>;
    /// Deletes a message of the plugin.
    async fn delete_post(&self, message: u64) -> Result<(), PostError>;
    /// A sound of a running activity begins, unless this refuses it. Its
    /// frames and its end come behind this. This must not wait.
    fn sound_started(&self, sound: NewSound) -> Result<(), PlayError>;
    /// 20 ms of a sound for its room: 960 samples at 48 kHz, or as many pairs
    /// of left and right. They come as fast as they are heard, a few at once
    /// after a delay. This must not wait.
    fn sound_frame(&self, activity: ActivityId, sound: SoundId, samples: Vec<i16>);
    /// A sound is over, whoever ended it. This must not wait.
    fn sound_ended(&self, end: SoundEnd);
}
