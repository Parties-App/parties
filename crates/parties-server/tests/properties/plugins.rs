//! The requests about plugins, as the generator draws them.

use parties_perm::{ChannelId, UserId};
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::world::PostError;
use parties_proto::ids::SessionId;
use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::{self, client_frame::Body};
use parties_server::world::AskingPlugin;
use parties_testkit::TestPlugin;
use proptest::prelude::*;

use super::common::mirror::Mirror;
use super::common::playing::{command, end, failed, line, plain, start};
use super::common::plugins::{announce, facts};
use super::common::{Client, Harness, OWNER_SEED};
use super::pick;

/// A plugin and a channel, for what a member does with the one in the other.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    plugin: u8,
    channel: u8,
    /// Before it, the owner turns this package on there.
    turned_on: Option<u8>,
}

fn place() -> impl Strategy<Value = Place> {
    let some = any::<u8>();
    (some, some, prop::option::weighted(0.5, 0u8..9)).prop_map(|(plugin, channel, turned_on)| {
        Place {
            plugin,
            channel,
            turned_on,
        }
    })
}

impl Place {
    /// Both by name. The plugin runs, if it is one that is wanted.
    fn plugin(self, h: &mut Harness, channels: &[ChannelId]) -> (String, ChannelId) {
        let channel = pick(channels, self.channel).unwrap_or(ChannelId(1));
        let plugin = match self.turned_on {
            Some(which) => {
                turns_on(h, &package(which), &[channel]);
                plugin_id(which)
            }
            None => a_plugin(h, self.plugin),
        };
        runs(h, &plugin);
        (plugin, channel)
    }
}

/// A request about plugins.
#[derive(Clone, Debug)]
pub enum PluginRequest {
    /// `arrives`: the package comes as well.
    Install {
        which: u8,
        arrives: bool,
    },
    /// The server comes with one, and it is added.
    Included {
        which: u8,
    },
    Approve {
        plugin: u8,
        stale: bool,
    },
    Configure {
        plugin: u8,
        what: u8,
    },
    Channels {
        plugin: u8,
        channels: Vec<u8>,
    },
    Enable {
        plugin: u8,
        on: bool,
    },
    Remove {
        plugin: u8,
        keep_files: bool,
    },
    List,
    /// Before it, a plugin that is wanted writes into a channel, and deletes
    /// that again.
    Write {
        plugin: u8,
        channel: u8,
        deletes: bool,
    },
    Start {
        at: Place,
    },
    End {
        activity: u8,
    },
    Command {
        at: Place,
        known: bool,
    },
    /// Before it, somebody gives a command and does not wait for the answer.
    Give {
        at: Place,
    },
    /// Before it, a plugin that is wanted answers all that wait.
    Answer {
        plugin: u8,
        works: bool,
    },
    /// Before it, activities begin in the first channels, and a command waits
    /// for its answer.
    Scene {
        which: u8,
    },
    /// Before it, a plugin that is wanted does something with its activities.
    Acts {
        plugin: u8,
        channel: u8,
        what: u8,
    },
    /// Before it, a page of an activity is opened by whoever asks, or one of
    /// the open pages is closed.
    Page {
        which: u8,
        opens: bool,
    },
    /// `runs`: before it, a plugin that is wanted runs, or fails.
    Log {
        plugin: u8,
        runs: bool,
    },
}

/// A plugin that is on in the first channels runs, and has activities there.
pub fn scene() -> impl Strategy<Value = PluginRequest> {
    (0u8..6).prop_map(|which| PluginRequest::Scene { which })
}

pub fn requests() -> impl Strategy<Value = PluginRequest> {
    let some = any::<u8>();
    prop_oneof![
        6 => (0u8..12, prop::bool::weighted(0.8))
            .prop_map(|(which, arrives)| PluginRequest::Install { which, arrives }),
        3 => (0u8..12).prop_map(|which| PluginRequest::Included { which }),
        2 => (some, prop::bool::weighted(0.2)).prop_map(|(plugin, stale)| PluginRequest::Approve { plugin, stale }),
        6 => (some, 0u8..6).prop_map(|(plugin, what)| PluginRequest::Configure { plugin, what }),
        3 => (some, prop::collection::vec(some, 0..4))
            .prop_map(|(plugin, channels)| PluginRequest::Channels { plugin, channels }),
        5 => (some, prop::bool::weighted(0.4)).prop_map(|(plugin, on)| PluginRequest::Enable { plugin, on }),
        3 => (some, any::<bool>()).prop_map(|(plugin, keep_files)| PluginRequest::Remove { plugin, keep_files }),
        1 => Just(PluginRequest::List),
        4 => (some, some, any::<bool>())
            .prop_map(|(plugin, channel, deletes)| PluginRequest::Write { plugin, channel, deletes }),
        4 => (some, any::<bool>()).prop_map(|(plugin, runs)| PluginRequest::Log { plugin, runs }),
        6 => place().prop_map(|at| PluginRequest::Start { at }),
        2 => some.prop_map(|activity| PluginRequest::End { activity }),
        3 => (place(), prop::bool::weighted(0.8))
            .prop_map(|(at, known)| PluginRequest::Command { at, known }),
        3 => place().prop_map(|at| PluginRequest::Give { at }),
        1 => (some, any::<bool>()).prop_map(|(plugin, works)| PluginRequest::Answer { plugin, works }),
        8 => scene(),
        3 => (some, some, 0u8..8).prop_map(|(plugin, channel, what)| match what {
            0..4 => PluginRequest::Acts { plugin, channel, what },
            4..7 => PluginRequest::Page { which: plugin, opens: true },
            _ => PluginRequest::Page { which: plugin, opens: false },
        }),
    ]
}

fn plugin_id(which: u8) -> String {
    format!("org.example.plugin{}", which % 3)
}

/// Three plugins in four versions each, which ask for different things and
/// have different settings.
fn package(which: u8) -> TestPlugin {
    let id = plugin_id(which);
    let (asks, settings) = match which / 3 {
        0 => ("", ""),
        1 => ("chat-post = true", TWO_SETTINGS),
        2 => ("chat-read = true\nchat-post = true", TWO_SETTINGS),
        _ => ("", ONE_SETTING),
    };
    let activity = match which / 3 {
        0 => ACTIVITY_ANYWHERE,
        1 => ACTIVITY_IN_VOICE,
        _ => "",
    };
    let settings = format!("{activity}{settings}{COMMAND}");
    let plugin = TestPlugin::new(&id, &format!("{}.0.0", which / 3 + 1));
    plugin.asking(asks).with_settings(&settings)
}

const ACTIVITY_ANYWHERE: &str =
    "[activity]\nchannels = [\"voice\", \"text\"]\nper-channel = 2\nopens = \"nothing\"\n";
const ACTIVITY_IN_VOICE: &str = "[activity]\nchannels = [\"voice\"]\nopens = \"nothing\"\n";
const COMMAND: &str = "[[command]]\nname = \"play\"\nsummary = \"label\"\n";
const ONE_SETTING: &str = "[[setting]]\nkey = \"greeting\"\nkind = \"text\"\nlabel = \"label\"\n";
const TWO_SETTINGS: &str = "\
[[setting]]\nkey = \"greeting\"\nkind = \"text\"\nlabel = \"label\"\n\
[[setting]]\nkey = \"token\"\nkind = \"secret\"\nlabel = \"label\"\n";

/// Every other time one that has activities, if there is one.
fn a_plugin(h: &Harness, index: u8) -> String {
    let d = h.durable();
    let mut ids: Vec<&PluginId> = d.activities.values().map(|one| &one.plugin).collect();
    if ids.is_empty() || index % 4 < 2 {
        ids = d.plugins.keys().collect();
    }
    let known = pick(&ids, index).filter(|_| index != 255);
    known.map_or_else(|| "org.example.unknown".to_owned(), ToString::to_string)
}

/// A plugin that is wanted writes, and it is taken exactly where the owner lets
/// it write.
fn writes(h: &mut Harness, plugin: &str, channel: ChannelId, deletes: bool) {
    let wanted = h.plugins.runs.wanted.keys();
    let Some(id) = wanted.into_iter().find(|id| id.as_str() == plugin).cloned() else {
        return;
    };
    let kept = &h.durable().plugins[&id];
    let may = kept.approved.contains("chat-post") && kept.channels.contains(&channel);
    let run = h.plugin_run(plugin);
    let posted = h.plugin_asks(plugin, run, |world| world.post(channel.0, "a word"));
    let posted = posted.expect("it is wanted");
    assert_eq!(posted.is_ok(), may, "{posted:?}");
    match posted {
        Ok(message) if deletes => {
            let gone = h.plugin_asks(plugin, run, |world| world.delete_post(message));
            assert_eq!(gone, Some(Ok(())));
        }
        Ok(_) => {}
        Err(error) => assert_eq!(error, PostError::NoSuchChannel),
    }
}

/// A plugin that is wanted runs, if it does not yet.
fn runs(h: &mut Harness, plugin: &str) -> bool {
    let is_wanted = (h.plugins.runs.wanted.keys()).any(|wanted| wanted.as_str() == plugin);
    if is_wanted && h.playing(plugin).is_none() {
        h.plays(plugin);
    }
    is_wanted
}

/// The owner turns a package on in the first four channels, starts what it has
/// there and gives it a command.
fn begins(h: &mut Harness, which: u8, channels: &[ChannelId]) {
    let first = &channels[..channels.len().min(4)];
    turns_on(h, &package(which), first);
    let plugin = plugin_id(which);
    if let Some(owner) = owner_of(h)
        && runs(h, &plugin)
    {
        for channel in first {
            h.request(owner, start(&plugin, *channel));
        }
        if let Some(channel) = first.first() {
            h.leaves_open(owner, &plugin, *channel);
        }
        // Everybody who is there looks at one.
        for client in everybody(h) {
            opens_page(h, client, which);
        }
    }
}

/// Somebody opens a page of one of the activities, and has it exactly when they
/// may and its plugin runs.
fn opens_page(h: &mut Harness, by: Client, which: u8) {
    let activities: Vec<u64> = h.durable().activities.keys().map(|id| id.0).collect();
    let Some(activity) = pick(&activities, which) else {
        assert!(h.open_page(by, 1).is_err(), "there is nothing to open");
        return;
    };
    let may = h.may_open_page(by, activity);
    let opened = h.open_page(by, activity);
    assert_eq!(opened.is_ok(), may, "{opened:?}");
}

/// The owner, if one is there.
fn owner_of(h: &Harness) -> Option<Client> {
    let owner = h.durable().owner?;
    everybody(h).into_iter().find(|client| client.user == owner)
}

/// All who are signed in. Nothing goes by the seed of these.
fn everybody(h: &Harness) -> Vec<Client> {
    let mirrors = h.mirrors.iter();
    let client = |(session, mirror): (&SessionId, &Mirror)| Client {
        seed: OWNER_SEED,
        session: *session,
        user: UserId(mirror.user),
    };
    mirrors.map(client).collect()
}

/// The owner turns a plugin on in these channels, as far as that goes.
fn turns_on(h: &mut Harness, plugin: &TestPlugin, channels: &[ChannelId]) {
    let Some(owner) = owner_of(h) else {
        return;
    };
    let Ok(plugin) = h.install_with(owner, plugin, "") else {
        return;
    };
    h.approve_all(owner, &plugin);
    let plugin_id = plugin.to_string();
    let turn_on = v2::EnablePlugin {
        plugin_id: plugin_id.clone(),
        enabled: true,
    };
    h.ok(owner, Body::EnablePlugin(turn_on));
    let on = v2::SetPluginChannels {
        plugin_id,
        channel_ids: channels.iter().map(|channel| channel.0).collect(),
    };
    // The channel may be one the owner does not have, or a category.
    h.request(owner, Body::SetPluginChannels(on));
}

/// A plugin does something with its activities.
fn acts(h: &mut Harness, plugin: &str, channel: ChannelId, by: u64, what: u8) {
    let Some(playing) = h.playing(plugin) else {
        return;
    };
    let one = playing.told().activities.keys().next().copied();
    let act = |world: &mut AskingPlugin<'_>| match (what, one) {
        (1, Some(activity)) => world.end_activity(activity),
        (2, Some(activity)) => {
            world.set_status(activity, Some(line(&format!("in {}", channel.0))));
        }
        (3, Some(activity)) => world.set_status(activity, None),
        _ => drop(world.start_activity(channel.0, by)),
    };
    let done = h.plugin_asks(plugin, playing.run, act);
    assert!(done.is_some(), "it is wanted");
}

impl PluginRequest {
    pub fn body(&self, h: &mut Harness, by: Client, channels: &[ChannelId]) -> Body {
        // Sooner or later the files of what was removed are gone.
        if !matches!(self, Self::Install { arrives: false, .. }) {
            h.plugin_files_gone();
        }
        match self {
            Self::Install { which, .. } => announce(&package(*which).pack()),
            Self::Included { which } => {
                let plugin = package(*which);
                h.comes_with(std::slice::from_ref(&plugin));
                h.add_included(&plugin)
            }
            Self::Approve { plugin, stale } => {
                let plugin_id = a_plugin(h, *plugin);
                let of =
                    |facts: &&parties_server::plugins::PluginFacts| facts.id.as_str() == plugin_id;
                let facts = h.plugins.packages.values().find(of);
                Body::ApprovePlugin(v2::ApprovePlugin {
                    version: facts
                        .filter(|_| !stale)
                        .map_or("0.0.1".to_owned(), |facts| facts.version.clone()),
                    capabilities: facts.map_or(Vec::new(), |facts| facts.asked().to_vec()),
                    sha512: facts.map_or([0; 64], |facts| facts.sha512).to_vec().into(),
                    plugin_id,
                })
            }
            Self::Configure { plugin, what } => {
                let secret = |text: &str| {
                    Value::Secret(v2::PluginSecret {
                        value: text.to_owned(),
                    })
                };
                let (key, value) = match what {
                    0 => ("greeting", Some(Value::Text("hello".to_owned()))),
                    1 => ("greeting", None),
                    2 => ("token", Some(secret("hush"))),
                    3 => ("token", None),
                    4 => ("token", Some(Value::Text("said aloud".to_owned()))),
                    _ => ("nothing", None),
                };
                Body::ConfigurePlugin(v2::ConfigurePlugin {
                    plugin_id: a_plugin(h, *plugin),
                    changes: vec![v2::PluginSettingChange {
                        key: key.to_owned(),
                        value,
                    }],
                })
            }
            Self::Channels {
                plugin,
                channels: picks,
            } => Body::SetPluginChannels(v2::SetPluginChannels {
                plugin_id: a_plugin(h, *plugin),
                channel_ids: picks
                    .iter()
                    .filter_map(|index| pick(channels, *index))
                    .map(|channel| channel.0)
                    .collect(),
            }),
            Self::Enable { plugin, on } => Body::EnablePlugin(v2::EnablePlugin {
                plugin_id: a_plugin(h, *plugin),
                enabled: *on,
            }),
            Self::Remove { plugin, keep_files } => Body::RemovePlugin(v2::RemovePlugin {
                plugin_id: a_plugin(h, *plugin),
                keep_files: *keep_files,
            }),
            Self::List => Body::ListPlugins(v2::ListPlugins::default()),
            Self::Write {
                plugin,
                channel,
                deletes,
            } => {
                let plugin = a_plugin(h, *plugin);
                if let Some(channel) = pick(channels, *channel) {
                    writes(h, &plugin, channel, *deletes);
                }
                Body::ListPlugins(v2::ListPlugins::default())
            }
            Self::Start { at } => {
                let (plugin, channel) = at.plugin(h, channels);
                start(&plugin, channel)
            }
            Self::End { activity } => {
                let there: Vec<u64> = h.durable().activities.keys().map(|id| id.0).collect();
                end(pick(&there, *activity).unwrap_or(1))
            }
            Self::Command { at, known } => {
                let (plugin, channel) = at.plugin(h, channels);
                command(&plugin, channel, if *known { "play" } else { "stop" })
            }
            Self::Give { at } => {
                let (plugin, channel) = at.plugin(h, channels);
                h.leaves_open(by, &plugin, channel);
                Body::ListPlugins(v2::ListPlugins::default())
            }
            Self::Answer { plugin, works } => {
                let plugin = a_plugin(h, *plugin);
                let words = plain("a word");
                let answer = if *works { Ok(words) } else { Err(words) };
                h.answers_all(&plugin, Some(answer));
                Body::ListPlugins(v2::ListPlugins::default())
            }
            Self::Scene { which } => {
                begins(h, *which, channels);
                Body::ListPlugins(v2::ListPlugins::default())
            }
            Self::Acts {
                plugin,
                channel,
                what,
            } => {
                let plugin = a_plugin(h, *plugin);
                let members: Vec<u64> = h.durable().members.keys().map(|user| user.0).collect();
                if let (Some(channel), Some(by)) = (pick(channels, *channel), pick(&members, *what))
                {
                    acts(h, &plugin, channel, by, *what);
                }
                Body::ListPlugins(v2::ListPlugins::default())
            }
            Self::Page { which, opens } => {
                if *opens {
                    opens_page(h, by, *which);
                } else {
                    let pages = h.open_pages();
                    let one = pick(&pages.iter().collect::<Vec<_>>(), *which);
                    if let Some(page) = one {
                        h.close_page(page);
                    }
                }
                Body::ListPlugins(v2::ListPlugins::default())
            }
            Self::Log { plugin, runs } => {
                let plugin_id = a_plugin(h, *plugin);
                if (h.plugins.runs.wanted.keys()).any(|wanted| wanted.as_str() == plugin_id) {
                    if *runs {
                        h.plays(&plugin_id);
                    } else {
                        // Every other time it is to start again by itself.
                        let retry_at = (plugin % 2 == 0).then_some(h.now);
                        let run = h.plugin_run(&plugin_id);
                        // Its host says that no answer comes any more.
                        h.answers_all(&plugin_id, None);
                        h.plugin_became(&plugin_id, run, failed(retry_at));
                    }
                }
                Body::FetchPluginLog(v2::FetchPluginLog { plugin_id })
            }
        }
    }

    /// The server took the announcement: the package comes, or does not.
    pub fn bring(&self, h: &mut Harness, by: Client, token: &[u8]) {
        let Self::Install {
            which,
            arrives: true,
        } = self
        else {
            return;
        };
        let token = token.try_into().expect("a token");
        let ticket = h.world.plugin_ticket(by.session, &token, h.now);
        let ticket = ticket.expect("the token is good");
        let facts = facts(&package(*which).pack());
        if h.world.plugin_checked(&ticket, facts.clone()).is_ok() {
            let (installed, outcome) = h.world.plugin_placed(&ticket, h.now);
            h.absorb(outcome);
            h.plugins
                .packages
                .insert(installed.expect("as it was checked"), facts);
        }
    }
}
