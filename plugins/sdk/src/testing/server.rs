//! A server part in a test.

use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use super::{MAX_ROUNDS, TestParty};
use crate::message::{MAX_THINGS, read, write};
use crate::server::stage::Stage;
use crate::server::{Activity, ChatMessage, Command, ServerPart, StartError, View};
use crate::text::Text;
use crate::wit::server::parties::plugin::events::{Event as Given, ViewMessage};
use crate::{ActivityId, ChannelId, MemberId, Talk, ViewId};

type FromPage<S> = <<S as ServerPart>::Talk as Talk>::FromPage;
type FromServer<S> = <<S as ServerPart>::Talk as Talk>::FromServer;

/// The server part of a plugin in a [`TestParty`]. Every method hands it one
/// event and returns when it is done with it and with what it caused.
pub struct TestServer<S: ServerPart> {
    party: TestParty,
    stage: Stage<S>,
}

impl<S: ServerPart> TestServer<S> {
    /// Starts the plugin.
    ///
    /// # Panics
    ///
    /// When it does not start ([`try_new`](Self::try_new)).
    #[must_use]
    pub fn new(party: TestParty) -> Self {
        Self::try_new(party).unwrap_or_else(|why| panic!("the plugin does not start: {why}"))
    }

    /// Starts the plugin, as the server does: [`Event::Configured`] and the
    /// activities that were there.
    ///
    /// [`Event::Configured`]: crate::server::Event::Configured
    ///
    /// # Errors
    ///
    /// Why it does not start.
    pub fn try_new(party: TestParty) -> Result<Self, String> {
        let stage = Stage::start(party.outside())?;
        let mut server = Self { party, stage };
        let mut activities: Vec<Activity> = {
            let world = server.party.world();
            world.activities.values().cloned().collect()
        };
        server.hear(Given::Configured);
        for activity in &mut activities {
            activity.resumed = true;
            server.hear(Given::ActivityStarted(*activity));
        }
        Ok(server)
    }

    /// The server part itself, to look at.
    #[must_use]
    pub fn part(&self) -> &S {
        self.stage.part()
    }

    /// The party it is in.
    #[must_use]
    pub fn party(&self) -> &TestParty {
        &self.party
    }

    #[cfg(test)]
    pub(crate) fn stage_for_tests(&self) -> &Stage<S> {
        &self.stage
    }

    fn hear(&mut self, event: Given) {
        now(self.stage.hear(event));
        for _ in 0..MAX_ROUNDS {
            let caused = self.party.world().events.pop_front();
            match caused {
                Some(event) => now(self.stage.hear(event)),
                None => return,
            }
        }
        panic!("what the plugin does causes events without an end");
    }

    /// The settings or the channels were changed.
    pub fn configure(&mut self) {
        self.hear(Given::Configured);
    }

    /// The plugin is stopped and started again, as with the server: what is in
    /// the folder is there, the activities go on, and all pages are closed.
    /// What was said to them and not read is gone.
    pub fn restart(&mut self) {
        self.hear(Given::Stopping);
        self.fail();
    }

    /// The same, when it is killed: it does not hear that it ends.
    ///
    /// # Panics
    ///
    /// When it does not start again.
    pub fn fail(&mut self) {
        {
            let mut world = self.party.world();
            world.views.clear();
            world.said.clear();
            world.events.clear();
        }
        *self = Self::new(self.party.clone());
    }

    /// A member starts an activity. Whether they are in the channel for it is
    /// not looked at: only what the plugin does itself is held to that
    /// ([`Party::start_activity`](crate::server::Party::start_activity)).
    ///
    /// # Errors
    ///
    /// When there is one in the channel, and so on.
    pub fn start_activity(
        &mut self,
        channel: ChannelId,
        by: MemberId,
    ) -> Result<ActivityId, StartError> {
        let started = self.party.world().start(channel, by);
        self.hear_what_was_caused();
        started
    }

    /// Somebody ends an activity.
    pub fn end_activity(&mut self, activity: ActivityId) {
        self.party.world().end(activity);
        self.hear_what_was_caused();
    }

    fn hear_what_was_caused(&mut self) {
        let first = self.party.world().events.pop_front();
        if let Some(event) = first {
            self.hear(event);
        }
    }

    /// A member opens a page of an activity, in English.
    ///
    /// # Panics
    ///
    /// When there is no such activity.
    pub fn open(&mut self, activity: ActivityId, member: MemberId) -> ViewId {
        let view = {
            let mut world = self.party.world();
            let runs = world.activities.contains_key(&activity);
            assert!(runs, "there is no activity {activity} to open");
            let id = world.new_id();
            world.views.insert(id, activity);
            View {
                id,
                activity,
                member: world.member(member),
                language: "en".to_owned(),
            }
        };
        let id = view.id;
        self.hear(Given::ViewOpened(view));
        id
    }

    /// A page is closed.
    pub fn close(&mut self, view: ViewId) {
        let was_open = self.party.world().views.remove(&view).is_some();
        if was_open {
            self.hear(Given::ViewClosed(view));
        }
    }

    /// A page says something.
    ///
    /// # Panics
    ///
    /// When the message is none that could be sent.
    pub fn say(&mut self, view: ViewId, message: &FromPage<S>) {
        let message = write(message, crate::client::MAX_MESSAGE_LEN);
        self.say_bytes(view, &message.expect("a message that can be sent"));
    }

    /// A page sends these bytes, as somebody with a client of their own can. The
    /// server closes a page that sends more than one may.
    pub fn say_bytes(&mut self, view: ViewId, data: &[u8]) {
        if data.len() > crate::client::MAX_MESSAGE_LEN {
            return self.close(view);
        }
        let activity = self.party.world().views.get(&view).copied();
        if let Some(activity) = activity {
            self.hear(Given::ViewMessage(ViewMessage {
                view,
                activity,
                // The view says who it is.
                member: 0,
                data: data.to_owned(),
            }));
        }
    }

    /// What was said to a page since it was asked last.
    ///
    /// # Panics
    ///
    /// When a page could not read it: its lists have too many things.
    #[must_use]
    pub fn told(&mut self, view: ViewId) -> Vec<FromServer<S>> {
        let said = self.party.world().said_to(view).into_iter();
        let said = said.map(|data| {
            let most = format!("a page reads {MAX_THINGS} things");
            read(&data).unwrap_or_else(|why| panic!("no page can read this: {why} ({most})"))
        });
        said.collect()
    }

    /// Somebody comes into a voice channel, and out of the one they were in.
    /// Nothing is heard of somebody who is there.
    ///
    /// # Panics
    ///
    /// When the plugin is not on for such a channel, as all of these.
    pub fn join_voice(&mut self, channel: ChannelId, member: MemberId) {
        let before = self.party.world().room_of(member);
        if let Some(before) = before.filter(|before| *before != channel) {
            self.leave_voice(before, member);
        }
        if let Some(presence) = self.party.voice(channel, member, true) {
            self.hear(Given::VoiceJoined(presence));
        }
    }

    /// Somebody leaves it. Nothing is heard of somebody who is not there.
    pub fn leave_voice(&mut self, channel: ChannelId, member: MemberId) {
        if let Some(presence) = self.party.voice(channel, member, false) {
            self.hear(Given::VoiceLeft(presence));
        }
    }

    /// A member gives a command in a channel: `"skip"` and what is behind it.
    /// The answer is there when the plugin gave it at once, and otherwise one of
    /// the [`late_answers`](Self::late_answers).
    pub fn command(
        &mut self,
        channel: ChannelId,
        member: MemberId,
        name: &str,
        arguments: &str,
    ) -> Option<Result<Text, Text>> {
        let command = {
            let mut world = self.party.world();
            world.expect_channel(channel);
            let room = world.room_of(member);
            let activity_in = |channel| {
                let activities = world.activities.values();
                let mut there = activities.filter(|one| one.channel == channel);
                there.next_back().map(|activity| activity.id)
            };
            let activity = room.and_then(activity_in).or_else(|| activity_in(channel));
            Command {
                id: world.begin_command(self.party.now()),
                channel,
                room,
                activity,
                member: world.member(member),
                name: name.to_owned(),
                arguments: arguments.to_owned(),
            }
        };
        let id = command.id;
        self.hear(Given::Command(command));
        self.party.world().answer_to(id)
    }

    /// The answers the plugin gave to commands of before, since this was asked
    /// last.
    #[must_use]
    pub fn late_answers(&mut self) -> Vec<Result<Text, Text>> {
        self.party.world().take_answers()
    }

    /// Somebody writes into the chat of a channel.
    pub fn chat(&mut self, channel: ChannelId, author: MemberId, text: &str) {
        let message = {
            let mut world = self.party.world();
            world.expect_channel(channel);
            ChatMessage {
                id: world.new_id(),
                channel,
                author: world.member(author),
                text: text.to_owned(),
            }
        };
        self.hear(Given::ChatMessage(message));
    }

    /// So much time passes, and every alarm in it comes at its moment.
    pub fn pass(&mut self, ms: u64) {
        let end = self.party.now() + ms;
        while let Some(at) = self.next_alarm(end) {
            self.party.clock.go_to(at);
            self.ring();
        }
        self.party.clock.go_to(end);
    }

    /// When the next alarm is, if it is until then.
    pub(super) fn next_alarm(&mut self, end: u64) -> Option<u64> {
        self.stage.next_alarm().filter(|at| *at <= end)
    }

    /// Hands on all alarms whose time has come.
    ///
    /// # Panics
    ///
    /// When they are set for now again and again.
    pub(super) fn ring(&mut self) {
        for _ in 0..MAX_ROUNDS {
            if !now(self.stage.ring()) {
                return;
            }
            self.hear_what_was_caused();
        }
        panic!("the plugin asks to be woken now without an end");
    }
}

/// A handler in a test has nothing to wait for: what it asks is answered at
/// once.
fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("the plugin waits for something that is not there in a test"),
    }
}
