//! What a plugin can ask about the party, and what it can do in it.

use async_trait::async_trait;

pub use crate::bindings::parties::plugin::activities::{StartError, Status};
pub use crate::bindings::parties::plugin::events::{
    Activity, ChatMessage, Command, CommandId, Event, Presence, View, ViewMessage,
};
pub use crate::bindings::parties::plugin::party::{Channel, Right, RoleAnswer};
pub use crate::bindings::parties::plugin::settings::Value;
pub use crate::bindings::parties::plugin::types::{
    ActivityId, Argument, ArgumentValue, ChannelId, Member, MemberId, Message, Text, Timed, ViewId,
};
use crate::queues::Credit;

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
    /// with [`Run::activity_started`](crate::Run::activity_started) before
    /// this answers, so that the plugin can use it at once.
    async fn start_activity(
        &self,
        channel: ChannelId,
        by: MemberId,
    ) -> Result<ActivityId, StartError>;
    /// The new status line of a running activity. It comes at most once a
    /// second for each.
    async fn set_status(&self, activity: ActivityId, status: Option<Status>);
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
}
