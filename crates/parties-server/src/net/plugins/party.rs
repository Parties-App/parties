//! What a plugin asks of the server, brought to the world and back.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::Credit;
use parties_plugin_host::world::{
    ActivityId, Channel, ChannelId, CommandId, Member, MemberId, NewSound, PlayError, PostError,
    Right, RoleAnswer, SoundEnd, SoundId, StartError, Status, Text, Value, ViewId, World as Asked,
};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::Instant;

use crate::net::command::{Command, HostAction};
use crate::net::wall_clock;
use crate::outcome::Outcome;
use crate::plugins::RunId;
use crate::world::AskingPlugin;

/// The most members the world is asked for at a time.
const MAX_MEMBERS_ASKED: usize = 1000;
/// A plugin asks the world once in this time on average: it stands in line
/// with the requests of the members.
const BETWEEN_QUESTIONS: Duration = Duration::from_millis(1);
/// It may be behind by this much, and then asks without a pause.
const QUESTIONS_SAVED: Duration = Duration::from_millis(100);

/// The clock of the party: the time of day when the server started, and from
/// then on steady.
#[derive(Clone, Copy, Debug)]
pub(super) struct PartyClock {
    at_start: u64,
    start: std::time::Instant,
}

impl PartyClock {
    pub fn start() -> Self {
        Self {
            at_start: wall_clock().0,
            start: std::time::Instant::now(),
        }
    }

    fn now_ms(&self) -> u64 {
        let passed = u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.at_start.saturating_add(passed)
    }
}

/// The server as one run of a plugin sees it.
pub(super) struct Party {
    plugin: PluginId,
    run: RunId,
    world: mpsc::Sender<Command>,
    clock: PartyClock,
    /// Whether the plugin may ask already: it waits until the world knows that
    /// it runs, and tells it of all that changes after an answer.
    may_ask: watch::Receiver<bool>,
    /// When the next question may be asked.
    next: Mutex<Instant>,
}

impl Party {
    pub fn new(
        plugin: PluginId,
        run: RunId,
        world: mpsc::Sender<Command>,
        clock: PartyClock,
        may_ask: watch::Receiver<bool>,
    ) -> Self {
        Self {
            plugin,
            run,
            world,
            clock,
            may_ask,
            next: Mutex::new(Instant::now()),
        }
    }

    /// Waits until the plugin may ask again.
    async fn turn(&self) {
        let at = {
            let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
            let earliest = Instant::now().checked_sub(QUESTIONS_SAVED);
            let at = earliest.map_or(*next, |earliest| earliest.max(*next));
            *next = at + BETWEEN_QUESTIONS;
            at
        };
        tokio::time::sleep_until(at).await;
    }

    /// Asks the world. `None` when nobody wants the plugin to run any more, or
    /// the world has ended.
    async fn ask<T: Send + 'static>(
        &self,
        question: impl FnOnce(&mut AskingPlugin<'_>) -> T + Send + 'static,
    ) -> Option<T> {
        self.turn().await;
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

    // The server has no activities, pages, commands and sound of
    // plugins yet (docs/architecture/21-plugins.md section 17): to a plugin
    // none of its channels can take one.

    async fn start_activity(&self, _: ChannelId, _: MemberId) -> Result<ActivityId, StartError> {
        Err(StartError::NoSuchChannel)
    }

    async fn set_status(&self, _: ActivityId, _: Option<Status>) {}

    async fn end_activity(&self, _: ActivityId) {}

    async fn send(&self, _: Vec<ViewId>, _: Vec<u8>) {}

    async fn set_picture(&self, _: ActivityId, _: String, _: Option<Vec<u8>>) {}

    fn taken(&self, _: Credit) {}

    fn command_answered(&self, _: CommandId, _: Option<Result<Text, Text>>) {}

    async fn post(&self, channel: ChannelId, text: String) -> Result<u64, PostError> {
        let posted = self.ask(move |world| world.post(channel, &text)).await;
        posted.unwrap_or(Err(PostError::NoSuchChannel))
    }

    async fn delete_post(&self, message: u64) -> Result<(), PostError> {
        let deleted = self.ask(move |world| world.delete_post(message)).await;
        deleted.unwrap_or(Err(PostError::NoSuchChannel))
    }

    fn sound_started(&self, _: NewSound) -> Result<(), PlayError> {
        Err(PlayError::NoSuchActivity)
    }

    fn sound_frame(&self, _: ActivityId, _: SoundId, _: Vec<i16>) {}

    fn sound_ended(&self, _: SoundEnd) {}
}

#[cfg(test)]
mod tests;
