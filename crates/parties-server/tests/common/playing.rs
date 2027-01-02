//! The plugins that run, as the test plays them: what each was told of its
//! activities and commands, and whether that is what the world has.

mod pages;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use parties_perm::ChannelId;
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::Usage;
use parties_plugin_host::world::Command;
use parties_proto::ids::SessionId;
use parties_proto::limits::MAX_ACTIVITIES;
use parties_proto::plugins::check_answer;
use parties_proto::v2::plugin_text::Kind;
use parties_proto::v2::{self, PluginText, client_frame::Body, response::Payload};
use parties_server::outcome::LateAnswer;
use parties_server::plugins::{Ear, FailedBecause, News, RunId, RunState};

use parties_testkit::TestPlugin;

pub use self::pages::HeldPage;
use super::plugins::runs;
use super::{Client, Harness};

/// What one run was told.
#[derive(Clone, Debug, Default)]
pub struct Told {
    /// The activities it has, each with whether it was there before.
    pub activities: BTreeMap<u64, bool>,
    /// The commands it did not answer yet.
    pub commands: Vec<Command>,
    /// The pages it knows, each with its activity.
    pub pages: BTreeMap<u64, u64>,
}

/// A command that was given without waiting for its answer.
#[derive(Clone, Copy, Debug)]
pub struct LeftOpen {
    session: SessionId,
    request_id: u32,
    run: RunId,
}

/// One run that goes on.
#[derive(Clone, Debug)]
pub struct Playing {
    pub run: RunId,
    told: Arc<Mutex<Told>>,
}

impl Playing {
    pub fn told(&self) -> MutexGuard<'_, Told> {
        self.told.lock().expect("what it was told")
    }

    /// What a run is told, noted on its way.
    pub fn listen(run: RunId, state: RunState) -> (Self, RunState) {
        let playing = Self {
            run,
            told: Arc::default(),
        };
        let RunState::Running { gauge, ear } = state else {
            panic!("a run that hears something runs");
        };
        let notes = playing.clone();
        let ear = Ear::new(move |news| {
            ear.hear(news.clone())?;
            notes.note(news);
            Ok(())
        });
        (playing, RunState::Running { gauge, ear })
    }

    fn note(&self, news: News) {
        let mut told = self.told();
        match news {
            News::Passed(_) => {}
            News::Started(activity) => {
                let before = told.activities.insert(activity.id, activity.resumed);
                assert_eq!(before, None, "it is told of a start once");
            }
            News::Ended(activity) => {
                let before = told.activities.remove(&activity);
                assert!(before.is_some(), "it knows what ends");
            }
            News::Command(command) => told.commands.push(command),
            News::Opened(view, _) => told.page_opened(view.id, view.activity),
            News::Closed(view) => told.page_closed(view),
            // The world hands on nothing that goes over a page.
            News::Said { .. } | News::Asked(..) => unreachable!("{news:?}"),
        }
    }
}

/// What a run takes that takes nothing.
pub const NOTHING: Usage = Usage {
    memory: 0,
    memory_limit: 0,
    disk: None,
    disk_limit: 0,
    processor: Duration::ZERO,
    running: Duration::ZERO,
};

pub fn failed(retry_at: Option<parties_perm::Timestamp>) -> RunState {
    RunState::Failed {
        because: FailedBecause::Plugin,
        reason: "it failed".to_owned(),
        retry_at,
    }
}

/// A plugin that can be in voice and text channels, so many times in one, and
/// has the command `play`.
pub fn player(id: &str, version: &str, channels: &str, per_channel: u32) -> TestPlugin {
    let settings = format!(
        "[activity]\nchannels = [{channels}]\nper-channel = {per_channel}\nopens = \"nothing\"\n\
         [[command]]\nname = \"play\"\nsummary = \"label\"\n"
    );
    TestPlugin::new(id, version).with_settings(&settings)
}

impl Harness {
    /// Installs a plugin, lets it do all it asks for and turns it on in these
    /// channels: it runs.
    pub fn play(&mut self, owner: Client, plugin: &TestPlugin, on: &[ChannelId]) -> Playing {
        let plugin = self.install(owner, plugin);
        self.approve_all(owner, &plugin);
        let plugin_id = plugin.to_string();
        self.ok(
            owner,
            Body::SetPluginChannels(v2::SetPluginChannels {
                plugin_id: plugin_id.clone(),
                channel_ids: on.iter().map(|channel| channel.0).collect(),
            }),
        );
        let enabled = true;
        self.ok(
            owner,
            Body::EnablePlugin(v2::EnablePlugin { plugin_id, enabled }),
        );
        self.plays(plugin.as_str())
    }

    /// The owner lets a plugin do all it asks for.
    pub fn approve_all(&mut self, owner: Client, plugin: &PluginId) {
        let facts = &self.plugins.packages[plugin];
        let approve = v2::ApprovePlugin {
            plugin_id: plugin.to_string(),
            version: facts.version.clone(),
            capabilities: facts.asked().to_vec(),
            sha512: facts.sha512.to_vec().into(),
        };
        self.ok(owner, Body::ApprovePlugin(approve));
    }

    /// The wanted run of a plugin runs from now on.
    pub fn plays(&mut self, plugin: &str) -> Playing {
        let run = self.plugin_run(plugin);
        self.plugin_became(plugin, run, runs(NOTHING, |_| ()));
        self.playing(plugin).expect("it runs")
    }

    /// The run of a plugin that goes on.
    pub fn playing(&self, plugin: &str) -> Option<Playing> {
        let id = PluginId::parse(plugin).expect("an id");
        self.plugins.playing.get(&id).cloned()
    }

    pub fn start(&mut self, by: Client, plugin: &str, channel: ChannelId) -> u64 {
        let response = self.request(by, start(plugin, channel));
        match response.payload {
            Some(Payload::StartActivity(started)) => started.activity_id,
            _ => panic!("it starts, and is not refused: {:?}", response.status),
        }
    }

    /// The answer to a request that was made before.
    pub fn answer(&mut self, client: Client, request_id: u32) -> Option<v2::RunCommandResult> {
        let answers = &mut self.plugins.answers;
        let is_it = |answer: &LateAnswer| {
            answer.session == client.session && answer.response.request_id == request_id
        };
        let at = answers.iter().position(is_it)?;
        let answer = answers.remove(at).response;
        assert_eq!(answer.status, None, "an answer of a plugin is no refusal");
        let Some(Payload::RunCommand(result)) = answer.payload else {
            panic!("only a command is answered later: {answer:?}");
        };
        check_answer(&result).expect("within the limits");
        Some(result)
    }

    /// A command, which its plugin has now. Which request it is.
    pub fn command(&mut self, by: Client, body: Body) -> u32 {
        let request_id = self.next_request;
        self.next_request += 1;
        let frame = v2::ClientFrame {
            request_id,
            reason: String::new(),
            body: Some(body),
        };
        let handled = self.world.handle(by.session, frame, self.now);
        self.absorb(handled.outcome);
        assert_eq!(handled.response, None, "it is taken, and answered later");
        request_id
    }

    /// A command nobody waits for the answer of. The server may refuse it.
    pub fn leaves_open(&mut self, by: Client, plugin: &str, channel: ChannelId) {
        let request_id = self.next_request;
        self.next_request += 1;
        let frame = v2::ClientFrame {
            request_id,
            reason: String::new(),
            body: Some(command(plugin, channel, "play")),
        };
        let handled = self.world.handle(by.session, frame, self.now);
        self.absorb(handled.outcome);
        if handled.response.is_none() {
            let run = self.plugin_run(plugin);
            self.plugins.left_open.push(LeftOpen {
                session: by.session,
                request_id,
                run,
            });
        }
    }

    /// The commands a plugin has not answered yet all get this answer.
    pub fn answers_all(&mut self, plugin: &str, answer: Option<Result<PluginText, PluginText>>) {
        let Some(playing) = self.playing(plugin) else {
            return;
        };
        let open = core::mem::take(&mut playing.told().commands);
        for command in open {
            self.command_is_answered(playing.run, command.id, answer.clone());
        }
    }

    /// The commands that wait for their answer.
    pub fn commands_under_way(&self) -> Vec<LeftOpen> {
        let open = self.plugins.left_open.iter().copied();
        let waits = |open: &LeftOpen| {
            self.mirrors.contains_key(&open.session) && self.answers_to(open).is_empty()
        };
        open.filter(waits).collect()
    }

    /// Nobody wants the run any more that has this command.
    pub fn is_given_up(&self, open: &LeftOpen) -> bool {
        let mut wanted = self.plugins.runs.wanted.values();
        !wanted.any(|wanted| wanted.id == open.run)
    }

    fn answers_to(&self, open: &LeftOpen) -> Vec<&v2::Response> {
        let answers = self.plugins.answers.iter();
        let is_it = |answer: &&LateAnswer| {
            answer.session == open.session && answer.response.request_id == open.request_id
        };
        answers
            .filter(is_it)
            .map(|answer| &answer.response)
            .collect()
    }

    /// Whoever gave a command is answered once: by the plugin as long as its
    /// run goes on, and for it as soon as nobody wants that any more.
    fn check_commands(&self) {
        for open in &self.plugins.left_open {
            match self.answers_to(open)[..] {
                [] if self.mirrors.contains_key(&open.session) => {
                    assert!(
                        !self.is_given_up(open),
                        "{open:?} waits for a run that is over"
                    );
                }
                [] => {}
                [answer] => {
                    let Some(Payload::RunCommand(result)) = &answer.payload else {
                        panic!("not what a command is answered with: {answer:?}");
                    };
                    check_answer(result).expect("within the limits");
                }
                ref more => panic!("{open:?} is answered twice: {more:?}"),
            }
        }
    }

    /// The run of a plugin answers a command.
    pub fn command_is_answered(
        &mut self,
        run: RunId,
        command: u64,
        answer: Option<Result<PluginText, PluginText>>,
    ) {
        let answered = self.world.command_answered(run, command, answer, self.now);
        self.absorb(answered);
    }

    /// The answer to a request. What waits for a plugin is answered by it on
    /// the spot.
    pub fn answered(&mut self, id: u32, answer: Option<v2::Response>) -> v2::Response {
        if let Some(answer) = answer {
            assert_eq!(answer.request_id, id);
            return answer;
        }
        self.included_arrives();
        let playing = self.plugins.playing.clone().into_iter();
        for (_, run) in playing {
            let open = core::mem::take(&mut run.told().commands);
            for command in open {
                let words = Some(Ok(plain(&command.name)));
                self.command_is_answered(run.run, command.id, words);
            }
        }
        let answers = &mut self.plugins.answers;
        let at = answers
            .iter()
            .position(|answer| answer.response.request_id == id);
        answers.remove(at.expect("it is answered by now")).response
    }

    /// The plugins that run know the activities the world has, and those are
    /// where and how many they may be.
    pub fn check_activities(&self) {
        let d = self.durable();
        for (id, playing) in &self.plugins.playing {
            let theirs = d.activities.values().filter(|one| one.plugin == *id);
            let theirs: BTreeSet<u64> = theirs.map(|one| one.id.0).collect();
            let told = playing.told();
            let told: BTreeSet<u64> = told.activities.keys().copied().collect();
            assert_eq!(told, theirs, "{id} knows its activities");
        }
        assert!(d.activities.len() <= MAX_ACTIVITIES);
        for activity in d.activities.values() {
            let plugin = &d.plugins[&activity.plugin];
            assert!(d.channels.contains_key(&activity.channel));
            if !self.plugins.offered {
                continue;
            }
            assert!(plugin.enabled, "a plugin that is off has none");
            assert!(plugin.channels.contains(&activity.channel));
            let wanted = self.plugins.runs.wanted.get(&activity.plugin);
            let run = wanted.expect("it is to run, or will be").id;
            let given_up = self.plugins.given_up.contains(&run);
            assert!(!given_up, "what failed for good has none");
        }
        self.check_commands();
        self.check_pages();
    }
}

/// A text of a plugin that is no message of it.
pub fn plain(text: &str) -> PluginText {
    PluginText {
        kind: Some(Kind::Plain(text.to_owned())),
    }
}

/// A line of an activity with nothing but this text.
pub fn line(text: &str) -> v2::ActivityStatus {
    v2::ActivityStatus {
        text: Some(plain(text)),
        progress: None,
    }
}

pub fn start(plugin: &str, channel: ChannelId) -> Body {
    Body::StartActivity(v2::StartActivity {
        plugin_id: plugin.to_owned(),
        channel_id: channel.0,
    })
}

pub fn end(activity_id: u64) -> Body {
    Body::EndActivity(v2::EndActivity { activity_id })
}

pub fn command(plugin: &str, channel: ChannelId, name: &str) -> Body {
    Body::RunCommand(v2::RunCommand {
        plugin_id: plugin.to_owned(),
        channel_id: channel.0,
        name: name.to_owned(),
        arguments: "loudly".to_owned(),
    })
}
