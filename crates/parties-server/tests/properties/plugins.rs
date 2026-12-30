//! The requests about plugins, as the generator draws them.

use std::time::Duration;

use parties_perm::ChannelId;
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::Usage;
use parties_plugin_host::world::PostError;
use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::{self, client_frame::Body};
use parties_server::plugins::RunState;
use parties_testkit::TestPlugin;
use proptest::prelude::*;

use super::common::plugins::{announce, facts, runs};
use super::common::{Client, Harness};
use super::pick;

/// A request about plugins.
#[derive(Clone, Debug)]
pub enum PluginRequest {
    /// `arrives`: the package comes as well.
    Install {
        which: u8,
        arrives: bool,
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
    /// `runs`: before it, a plugin that is wanted runs, or fails.
    Log {
        plugin: u8,
        runs: bool,
    },
}

pub fn requests() -> impl Strategy<Value = PluginRequest> {
    let some = any::<u8>();
    prop_oneof![
        6 => (0u8..12, prop::bool::weighted(0.8))
            .prop_map(|(which, arrives)| PluginRequest::Install { which, arrives }),
        2 => (some, prop::bool::weighted(0.2)).prop_map(|(plugin, stale)| PluginRequest::Approve { plugin, stale }),
        6 => (some, 0u8..6).prop_map(|(plugin, what)| PluginRequest::Configure { plugin, what }),
        3 => (some, prop::collection::vec(some, 0..4))
            .prop_map(|(plugin, channels)| PluginRequest::Channels { plugin, channels }),
        2 => (some, any::<bool>()).prop_map(|(plugin, on)| PluginRequest::Enable { plugin, on }),
        2 => (some, any::<bool>()).prop_map(|(plugin, keep_files)| PluginRequest::Remove { plugin, keep_files }),
        1 => Just(PluginRequest::List),
        4 => (some, some, any::<bool>())
            .prop_map(|(plugin, channel, deletes)| PluginRequest::Write { plugin, channel, deletes }),
        2 => (some, any::<bool>()).prop_map(|(plugin, runs)| PluginRequest::Log { plugin, runs }),
    ]
}

/// Three plugins in four versions each, which ask for different things and
/// have different settings.
fn package(which: u8) -> Vec<u8> {
    let id = format!("org.example.plugin{}", which % 3);
    let (asks, settings) = match which / 3 {
        0 => ("", ""),
        1 => ("chat-post = true", TWO_SETTINGS),
        2 => ("chat-read = true\nchat-post = true", TWO_SETTINGS),
        _ => ("", ONE_SETTING),
    };
    let plugin = TestPlugin::new(&id, &format!("{}.0.0", which / 3 + 1));
    plugin.asking(asks).with_settings(settings).pack()
}

const ONE_SETTING: &str = "[[setting]]\nkey = \"greeting\"\nkind = \"text\"\nlabel = \"label\"\n";
const TWO_SETTINGS: &str = "\
[[setting]]\nkey = \"greeting\"\nkind = \"text\"\nlabel = \"label\"\n\
[[setting]]\nkey = \"token\"\nkind = \"secret\"\nlabel = \"label\"\n";

fn a_plugin(h: &Harness, index: u8) -> String {
    let ids: Vec<&PluginId> = h.durable().plugins.keys().collect();
    let known = pick(&ids, index).filter(|_| index != 255);
    known.map_or_else(|| "org.example.unknown".to_owned(), ToString::to_string)
}

fn running() -> RunState {
    let usage = Usage {
        memory: 0,
        memory_limit: 0,
        disk: 0,
        disk_limit: 0,
        processor: Duration::ZERO,
        running: Duration::ZERO,
    };
    runs(usage, |_| ())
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

fn failed() -> RunState {
    RunState::Failed {
        reason: "it failed".to_owned(),
        retry_at: None,
    }
}

impl PluginRequest {
    pub fn body(&self, h: &mut Harness, channels: &[ChannelId]) -> Body {
        // Sooner or later the files of what was removed are gone.
        if !matches!(self, Self::Install { arrives: false, .. }) {
            h.plugin_files_gone();
        }
        match self {
            Self::Install { which, .. } => announce(&package(*which)),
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
            Self::List => Body::ListPlugins(v2::ListPlugins {}),
            Self::Write {
                plugin,
                channel,
                deletes,
            } => {
                let plugin = a_plugin(h, *plugin);
                if let Some(channel) = pick(channels, *channel) {
                    writes(h, &plugin, channel, *deletes);
                }
                Body::ListPlugins(v2::ListPlugins {})
            }
            Self::Log { plugin, runs } => {
                let plugin_id = a_plugin(h, *plugin);
                if (h.plugins.runs.wanted.keys()).any(|wanted| wanted.as_str() == plugin_id) {
                    let state = if *runs { running() } else { failed() };
                    h.plugin_became(&plugin_id, h.plugin_run(&plugin_id), state);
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
        let facts = facts(&package(*which));
        if h.world.plugin_checked(&ticket, facts.clone()).is_ok() {
            let (installed, outcome) = h.world.plugin_placed(&ticket, h.now);
            h.absorb(outcome);
            h.plugins
                .packages
                .insert(installed.expect("as it was checked"), facts);
        }
    }
}
