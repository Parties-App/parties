//! What a plugin asks of the server, brought to the world and back.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::Credit;
use parties_plugin_host::world::{
    ActivityId, ActivityStatus, Channel, ChannelId, CommandId, Member, MemberId, NewSound,
    PlayError, PluginText, PostError, Right, RoleAnswer, SoundEnd, SoundId, StartError, Value,
    ViewId, World as Asked,
};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot, watch};

use super::pages::Book;
use crate::net::command::{Command, HostAction};
use crate::net::pace::Pace;
use crate::outcome::Outcome;
use crate::plugins::{PartyClock, RunId};
use crate::world::AskingPlugin;

/// The most members the world is asked for at a time.
const MAX_MEMBERS_ASKED: usize = 1000;
/// How often in a second a plugin asks the world on average: it stands in line
/// with the requests of the members.
const QUESTIONS_A_SECOND: u64 = 1000;
/// It may be behind by this much, and then asks without a pause.
const QUESTIONS_SAVED: Duration = Duration::from_millis(100);

/// The server as one run of a plugin sees it.
pub(super) struct Party {
    plugin: PluginId,
    run: RunId,
    world: mpsc::Sender<Command>,
    clock: PartyClock,
    /// Where what must not wait goes on its way to the world.
    runtime: Handle,
    /// Whether the plugin may ask already: it waits until the world knows that
    /// it runs, and tells it of all that changes after an answer.
    may_ask: watch::Receiver<bool>,
    /// How fast it asks.
    questions: Pace,
    /// The pages of this run.
    book: Arc<Book>,
}

impl Party {
    /// One for a run that starts from a task.
    pub fn new(
        plugin: PluginId,
        run: RunId,
        world: mpsc::Sender<Command>,
        clock: PartyClock,
        may_ask: watch::Receiver<bool>,
        book: Arc<Book>,
    ) -> Self {
        Self {
            plugin,
            run,
            world,
            clock,
            runtime: Handle::current(),
            may_ask,
            questions: Pace::new(QUESTIONS_A_SECOND, QUESTIONS_SAVED).without_savings(),
            book,
        }
    }

    /// Asks the world. `None` when nobody wants the plugin to run any more, or
    /// the world has ended.
    async fn ask<T: Send + 'static>(
        &self,
        question: impl FnOnce(&mut AskingPlugin<'_>) -> T + Send + 'static,
    ) -> Option<T> {
        tokio::time::sleep_until(self.questions.turn(1)).await;
        // An error is that the run is over: the world says so.
        let _ = self.may_ask.clone().wait_for(|may| *may).await;
        let (reply, answer) = oneshot::channel();
        let (plugin, run) = (self.plugin.clone(), self.run);
        let act: HostAction = Box::new(move |world, now| -> Outcome {
            let (answer, outcome) = world.plugin_asks(&plugin, run, now, question);
            // The plugin may have ended meanwhile.
            let _ = reply.send(answer);
            outcome
        });
        self.world.send(Command::Host { act }).await.ok()?;
        answer.await.ok()?
    }
}

#[async_trait]
impl Asked for Party {
    async fn members(&self, ids: Vec<MemberId>) -> Vec<Member> {
        let mut members = Vec::new();
        for ids in ids.chunks(MAX_MEMBERS_ASKED) {
            let ids = ids.to_vec();
            let found = self.ask(move |world| world.members(&ids)).await;
            members.extend(found.unwrap_or_default());
        }
        members
    }

    async fn channels(&self) -> Vec<Channel> {
        let channels = self.ask(|world| world.channels()).await;
        channels.unwrap_or_default()
    }

    async fn in_voice(&self, channel: ChannelId) -> Vec<Member> {
        let members = self.ask(move |world| world.in_voice(channel)).await;
        members.unwrap_or_default()
    }

    async fn allowed(&self, member: MemberId, channel: ChannelId, right: Right) -> bool {
        let allowed = self.ask(move |world| world.allowed(member, channel, right));
        allowed.await.unwrap_or(false)
    }

    async fn has_role_of(&self, member: MemberId, setting: &str) -> RoleAnswer {
        let setting = setting.to_owned();
        let answer = self.ask(move |world| world.has_role_of(member, &setting));
        answer.await.unwrap_or(RoleAnswer::No)
    }

    async fn setting(&self, key: &str) -> Option<Value> {
        let key = key.to_owned();
        self.ask(move |world| world.setting(&key)).await?
    }

    fn now_ms(&self) -> u64 {
        self.clock.now_ms()
    }

    async fn start_activity(
        &self,
        channel: ChannelId,
        by: MemberId,
    ) -> Result<ActivityId, StartError> {
        let started = self.ask(move |world| world.start_activity(channel, by));
        started.await.unwrap_or(Err(StartError::NoSuchChannel))
    }

    async fn set_status(&self, activity: ActivityId, status: Option<ActivityStatus>) {
        self.ask(move |world| world.set_status(activity, status))
            .await;
    }

    async fn end_activity(&self, activity: ActivityId) {
        self.ask(move |world| world.end_activity(activity)).await;
    }

    /// A plugin that says too much waits here, whatever its pages do.
    async fn send(&self, views: Vec<ViewId>, data: Vec<u8>) {
        tokio::time::sleep_until(self.book.turn(&views, data.len())).await;
        self.book.send(&views, &data.into());
    }

    async fn set_picture(&self, activity: ActivityId, name: String, data: Option<Vec<u8>>) {
        self.book.set_picture(activity, &name, data.map(Into::into));
    }

    fn taken(&self, credit: Credit) {
        self.book.taken(credit);
    }

    fn command_answered(&self, command: CommandId, answer: Option<Result<PluginText, PluginText>>) {
        let (run, world) = (self.run, self.world.clone());
        let act: HostAction =
            Box::new(move |world, now| world.command_answered(run, command, answer, now));
        // A plugin has so many commands at a time, and each is answered once.
        self.runtime.spawn(async move {
            // A world that has ended has nobody left to tell.
            let _ = world.send(Command::Host { act }).await;
        });
    }

    async fn post(&self, channel: ChannelId, text: String) -> Result<u64, PostError> {
        let posted = self.ask(move |world| world.post(channel, &text)).await;
        posted.unwrap_or(Err(PostError::NoSuchChannel))
    }

    async fn delete_post(&self, message: u64) -> Result<(), PostError> {
        let deleted = self.ask(move |world| world.delete_post(message)).await;
        deleted.unwrap_or(Err(PostError::NoSuchChannel))
    }

    // The server has no sound of plugins yet
    // (docs/architecture/21-plugins.md section 17).

    fn sound_started(&self, _: NewSound) -> Result<(), PlayError> {
        Err(PlayError::NoSuchActivity)
    }

    fn sound_frame(&self, _: ActivityId, _: SoundId, _: Vec<i16>) {}

    fn sound_ended(&self, _: SoundEnd) {}
}

#[cfg(test)]
mod tests;
