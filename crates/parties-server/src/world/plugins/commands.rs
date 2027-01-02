//! The commands members give plugins (`docs/architecture/21-plugins.md`
//! section 6).
//!
//! The world hands a command on and waits for nothing: the request is answered
//! when the plugin does, or when its host says that nothing came. A command is
//! here until then, also when whoever gave it is gone, so that nobody has more
//! of them under way by connecting anew.

use std::collections::BTreeMap;

use parties_perm::activities::takes_part;
use parties_perm::{ChannelId, Permissions, Timestamp, UserId, require};
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::world as host;
use parties_proto::ids::SessionId;
use parties_proto::limits::MAX_PLUGIN_COMMANDS_UNDER_WAY;
use parties_proto::plugins;
use parties_proto::request::RequestKind;
use parties_proto::v2::{self, PluginCommandOutcome, response::Payload};

use super::super::World;
use super::super::access::{Authorized, Reject, Reply};
use crate::model::ChannelKind;
use crate::outcome::{LateAnswer, Outcome};
use crate::plugins::{News, RunId};

/// A command a plugin has.
#[derive(Debug)]
pub(super) struct OpenCommand {
    plugin: PluginId,
    run: RunId,
    by: UserId,
    session: SessionId,
    /// The request to answer.
    request_id: u32,
}

/// The commands without an answer, by the number their plugin has for them.
pub(super) type OpenCommands = BTreeMap<u64, OpenCommand>;

impl World {
    /// `RunCommand`. The answer comes later.
    pub(in crate::world) fn run_command(
        &mut self,
        auth: &Authorized,
        request: v2::RunCommand,
        request_id: u32,
    ) -> Result<Reply, Reject> {
        plugins::check_command(&request)?;
        let (session, by) = (auth.session(), auth.user());
        let channel = ChannelId(request.channel_id);
        let kind = self.d.channels.get(&channel).map(|channel| channel.kind);
        let needed = |kind| takes_part(kind == ChannelKind::Voice);
        require(auth.held(), kind.map_or(Permissions::EMPTY, needed))?;
        let plugin = PluginId::parse(&request.plugin_id).ok_or_else(Reject::not_found)?;
        let ear = self.works_in(&plugin, channel);
        let ear = ear.ok_or_else(Reject::not_found)?;
        let facts = self.package_state(&plugin).facts();
        if !facts.is_some_and(|facts| facts.has_command(&request.name)) {
            return Err(Reject::not_found());
        }
        let open = self.plugin_desk()?.commands.values();
        if open.filter(|command| command.by == by).count() >= MAX_PLUGIN_COMMANDS_UNDER_WAY {
            return Err(Reject::limit(
                "two of your commands have no answer yet: wait for one",
            ));
        }
        let run = self.plugin_desk()?.runs.current_run(&plugin);
        let run = run.ok_or_else(Reject::not_found)?;

        let room = self.room_of(session, by);
        let room = room.filter(|room| self.works_in(&plugin, *room).is_some());
        let id = self.next_id();
        let command = host::Command {
            id,
            channel: channel.0,
            room: room.map(|room| room.0),
            activity: self.activity_near(&plugin, room, channel),
            member: host::Member {
                id: by.0,
                name: self.name_of(by),
            },
            name: request.name,
            arguments: request.arguments,
        };
        ear.hear(News::Command(command))
            .map_err(|_| Reject::limit("the plugin has too much to do"))?;
        let command = OpenCommand {
            plugin,
            run,
            by,
            session,
            request_id,
        };
        self.plugin_desk()?.commands.insert(id, command);
        Ok(Reply::Later)
    }

    /// The voice channel somebody is in: with the device that asks, or else
    /// with another.
    fn room_of(&self, session: SessionId, user: UserId) -> Option<ChannelId> {
        let theirs = self.sessions_of(user);
        let mut sessions = core::iter::once(session).chain(theirs);
        sessions.find_map(|session| self.session_voice_channel(session))
    }

    /// The activity of a plugin in the room of whoever gives a command, or else
    /// where they wrote it: the latest, if there are several.
    fn activity_near(
        &self,
        plugin: &PluginId,
        room: Option<ChannelId>,
        channel: ChannelId,
    ) -> Option<u64> {
        let latest = |channel: ChannelId| {
            let activities =
                self.activities_where(|one| one.plugin == *plugin && one.channel == channel);
            activities.last().map(|activity| activity.0)
        };
        room.and_then(latest).or_else(|| latest(channel))
    }

    /// A run of a plugin answered a command, or its host says that nothing
    /// came. Whoever gave it is told, once, if their connection is still there.
    pub fn command_answered(
        &mut self,
        run: RunId,
        command: u64,
        answer: Option<Result<v2::PluginText, v2::PluginText>>,
        now: Timestamp,
    ) -> Outcome {
        self.begin(now);
        let open = self.plugins.as_mut().map(|desk| &mut desk.commands);
        if let Some(open) = open
            && open.get(&command).is_some_and(|open| open.run == run)
            && let Some(command) = open.remove(&command)
        {
            self.answer(&command, answer);
        }
        self.finish()
    }

    /// The commands of runs nobody wants any more get no answer, and that is
    /// said at once.
    pub(super) fn settle_commands(&mut self) {
        let Some(desk) = &mut self.plugins else {
            return;
        };
        let runs = &desk.runs;
        let given_up = desk.commands.extract_if(.., |_, command| {
            !runs.is_current(&command.plugin, command.run)
        });
        let given_up: Vec<_> = given_up.map(|(_, command)| command).collect();
        for command in given_up {
            self.answer(&command, None);
        }
    }

    fn answer(
        &mut self,
        command: &OpenCommand,
        answer: Option<Result<v2::PluginText, v2::PluginText>>,
    ) {
        if !self.sessions.contains_key(&command.session) {
            return;
        }
        let (outcome, text) = match answer {
            Some(Ok(text)) => (PluginCommandOutcome::Answered, Some(text)),
            Some(Err(text)) => (PluginCommandOutcome::Failed, Some(text)),
            None => (PluginCommandOutcome::NoAnswer, None),
        };
        let result = v2::RunCommandResult {
            outcome: outcome.into(),
            text,
        };
        let response = v2::Response {
            request_id: command.request_id,
            status: None,
            payload: Some(Payload::RunCommand(result)),
        };
        self.answers.push(LateAnswer {
            session: command.session,
            kind: RequestKind::RunCommand,
            response,
        });
    }
}
