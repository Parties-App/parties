//! Plugins.

use core::fmt::Write as _;

use parties_core::{RequestError, TransferError};
use parties_plugin_api::manifest::{Asked, Capability};
use parties_plugin_api::{NetworkRule, Target, Transport};
use parties_proto::plugins::{ListedPlugin, check_log, listed};
use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::{self, PluginSettingKind, PluginState};

use super::{Run, Secrets};
use crate::ask::Asker;
use crate::command::{PluginCommand, SetTo};
use crate::error::CtlError;
use crate::output::{Output, PluginOutput};
use crate::text::visible;

/// What the server answers for a plugin or a setting it does not have, said
/// here where the list shows it.
fn not_found(what: &str) -> CtlError {
    RequestError::NotFound {
        message: format!("no such {what}"),
    }
    .into()
}

/// A package the server refused is its answer; anything else is a failure
/// on this side.
fn install_error(error: TransferError) -> CtlError {
    match error {
        TransferError::Refused(error) => error.into(),
        TransferError::Disconnected => RequestError::Disconnected.into(),
        other => CtlError::Local(other.to_string()),
    }
}

/// Whether the server knows what the package of a plugin in this state says.
const fn is_described(state: PluginState) -> bool {
    match state {
        PluginState::Off
        | PluginState::NeedsApproval
        | PluginState::NeedsSettings
        | PluginState::Preparing
        | PluginState::Running
        | PluginState::Failed => true,
        // The list has something this program cannot read.
        PluginState::Unspecified
        | PluginState::InstallAgain
        | PluginState::Checking
        | PluginState::Unreadable => false,
    }
}

/// The entries of `network` that together leave nothing out.
const ALL_OF_THE_INTERNET: [&str; 3] = ["network *", "network tcp://*:*", "network udp://*:*"];

/// Where an entry of `network` leads, in words: not everybody who approves it
/// knows what a `*` stands for.
fn where_to(rule: &NetworkRule) -> String {
    let named = |host: &dyn core::fmt::Display| visible(&host.to_string()).into_owned();
    match rule {
        NetworkRule::Http(Target::Every) => "every web site".to_owned(),
        NetworkRule::Http(Target::Below(parent)) => {
            format!("every web site below {}", named(parent))
        }
        NetworkRule::Http(Target::One(host)) => format!("the web site {}", named(host)),
        NetworkRule::Socket {
            transport,
            target,
            port,
        } => {
            let hosts = match target {
                Target::Every => "every computer on the internet".to_owned(),
                Target::Below(parent) => format!("every name below {}", named(parent)),
                Target::One(host) => named(host),
            };
            let by = match transport {
                Transport::Tcp => "TCP",
                Transport::Udp => "UDP",
            };
            let port = port.map_or("any port".to_owned(), |port| format!("port {port}"));
            format!("{hosts}, by {by} at {port}")
        }
    }
}

/// What a plugin asks for, in words.
fn in_words(asked: &str) -> String {
    let capability = match asked.parse::<Asked>() {
        Ok(Asked::Network(rule)) => return format!("connect to {}", where_to(&rule)),
        Ok(Asked::For(capability)) => capability,
        // A newer server knows more than this program.
        Err(_) => {
            return format!(
                "{} (this program does not know what that is)",
                visible(asked)
            );
        }
    };
    match capability {
        Capability::VoicePlay => "play sound in the voice channels it works in",
        Capability::VoiceListen => "hear everybody who speaks in the voice channels it works in",
        Capability::ChatPost => "write messages in the text channels it works in",
        Capability::ChatRead => "read all messages in the text channels it works in",
        Capability::Commands => "offer commands in the text channels it works in",
    }
    .to_owned()
}

/// What the owner is shown before they approve.
fn asks_for(plugin: &ListedPlugin) -> String {
    let info = &plugin.info;
    let mut text = format!(
        "{} {} ({}), by {}, asks to:\n",
        visible(&info.name),
        visible(&info.version),
        visible(&info.id),
        visible(&info.publisher)
    );
    for asked in &info.capabilities {
        let new = if info.unapproved.contains(asked) {
            "  (not approved yet)"
        } else {
            ""
        };
        let _ = writeln!(text, "  - {}{new}", in_words(asked));
    }
    if info.capabilities.is_empty() {
        text.push_str("  - nothing\n");
    }
    let asks = |entry: &&str| info.capabilities.iter().any(|asked| asked == entry);
    if ALL_OF_THE_INTERNET.iter().all(asks) {
        text.push_str("That is all of the internet.\n");
    }
    text
}

impl Run<'_> {
    async fn installed(&self) -> Result<Vec<ListedPlugin>, CtlError> {
        let page = self.fetch(v2::ListPlugins {}).await?;
        listed(page).map_err(|error| {
            CtlError::Local(format!("the list of the server cannot be read: {error}"))
        })
    }

    /// A plugin with what its package says. Without that nobody can say what
    /// it asks for or which settings it has.
    async fn described(&self, id: &str) -> Result<ListedPlugin, CtlError> {
        let plugin = self.plugin(id).await?;
        if is_described(plugin.info.state()) {
            Ok(plugin)
        } else {
            let message = plugin.info.reason;
            Err(RequestError::FailedPrecondition { message }.into())
        }
    }

    async fn plugin(&self, id: &str) -> Result<ListedPlugin, CtlError> {
        let plugins = self.installed().await?;
        plugins
            .into_iter()
            .find(|plugin| plugin.info.id == id)
            .ok_or_else(|| not_found("plugin"))
    }

    pub(super) async fn plugins(
        &self,
        command: &PluginCommand,
        secrets: Secrets,
        asker: &mut Asker<'_>,
    ) -> Result<Output, CtlError> {
        let changed = match command {
            PluginCommand::List => {
                let installed = self.installed().await?;
                return Ok(Output::Plugins(PluginOutput::List(installed)));
            }
            PluginCommand::Log { id } => {
                let lines = self.log(id).await?;
                return Ok(Output::Plugins(PluginOutput::Log(lines)));
            }
            PluginCommand::Activities => {
                let plugins = &self.state().plugins;
                if !plugins.offered {
                    // What it answers to every request about them.
                    return Err(RequestError::Unsupported.into());
                }
                let activities = plugins.activities.values();
                let activities = activities.map(|activity| v2::Activity::clone(activity));
                let activities = PluginOutput::Activities(activities.collect());
                return Ok(Output::Plugins(activities));
            }
            PluginCommand::End { activity } => {
                let activity_id = *activity;
                self.ask(v2::EndActivity { activity_id }).await?;
                return Ok(Output::Done);
            }
            PluginCommand::Install { .. } => {
                let package = secrets
                    .package
                    .ok_or_else(|| CtlError::Local("the package was not read".to_owned()))?;
                let installed = self.session.install_plugin(package).await;
                &installed.map_err(install_error)?
            }
            PluginCommand::Approve { id, yes } => {
                self.approve(id, *yes, asker).await?;
                id
            }
            PluginCommand::Set { id, key, value } => {
                self.configure(id, key, value, asker).await?;
                id
            }
            PluginCommand::Channels { id, channels } => {
                self.ask(v2::SetPluginChannels {
                    plugin_id: id.clone(),
                    channel_ids: channels.clone(),
                })
                .await?;
                id
            }
            PluginCommand::Enable { id, enabled } => {
                self.ask(v2::EnablePlugin {
                    plugin_id: id.clone(),
                    enabled: *enabled,
                })
                .await?;
                id
            }
            PluginCommand::Remove { id, keep_files } => {
                self.ask(v2::RemovePlugin {
                    plugin_id: id.clone(),
                    keep_files: *keep_files,
                })
                .await?;
                return Ok(Output::Done);
            }
        };
        let plugin = self.plugin(changed).await?;
        Ok(Output::Plugins(PluginOutput::One(Box::new(plugin))))
    }

    async fn log(&self, id: &str) -> Result<Vec<v2::PluginLogLine>, CtlError> {
        let plugin_id = id.to_owned();
        let log = self.ask(v2::FetchPluginLog { plugin_id }).await?;
        check_log(&log).map_err(|error| {
            CtlError::Local(format!("the log of the server cannot be read: {error}"))
        })?;
        Ok(log.lines)
    }

    /// Shows what a plugin asks for, and approves that and nothing else: the
    /// server refuses when it is another version by now.
    async fn approve(&self, id: &str, yes: bool, asker: &mut Asker<'_>) -> Result<(), CtlError> {
        let plugin = self.described(id).await?;
        asker.say(&asks_for(&plugin));
        if !yes && !asker.agreed("Allow it?")? {
            return Err(CtlError::Local("not approved; nothing changed".to_owned()));
        }
        self.ask(v2::ApprovePlugin {
            plugin_id: id.to_owned(),
            version: plugin.info.version,
            capabilities: plugin.info.capabilities,
        })
        .await?;
        Ok(())
    }

    async fn configure(
        &self,
        id: &str,
        key: &str,
        value: &SetTo,
        asker: &mut Asker<'_>,
    ) -> Result<(), CtlError> {
        let plugin = self.described(id).await?;
        let mut settings = plugin.settings.iter();
        let setting = settings
            .find(|setting| setting.key == key)
            .ok_or_else(|| not_found("setting"))?;
        let is_secret = setting.kind() == PluginSettingKind::Secret;
        let value = match value {
            SetTo::Unset => None,
            // It is in the history of the shell and in the list of processes.
            SetTo::Given(_) if is_secret => {
                return Err(crate::usage(format!(
                    "{key} is a secret: leave the value out, and it is asked for"
                )));
            }
            SetTo::Given(text) => Some(Value::Text(text.expose().to_owned())),
            SetTo::Asked if is_secret => Some(Value::Secret(v2::PluginSecret {
                value: asker.secret(&visible(&setting.label))?.to_string(),
            })),
            SetTo::Asked => {
                return Err(crate::usage(format!(
                    "a value for {key} is missing; --unset takes the one it has away"
                )));
            }
        };
        self.ask(v2::ConfigurePlugin {
            plugin_id: id.to_owned(),
            changes: vec![v2::PluginSettingChange {
                key: key.to_owned(),
                value,
            }],
        })
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_a_plugin_can_ask_for_is_said_in_words() {
        for capability in Capability::ALL {
            let asked = Asked::For(capability).to_string();
            assert!(in_words(&asked).contains(' '), "{asked}");
        }
        for (asked, words) in [
            ("example.org", "the web site example.org"),
            ("*.example.org", "every web site below example.org"),
            ("*", "every web site"),
            (
                "tcp://irc.example.org:6697",
                "irc.example.org, by TCP at port 6697",
            ),
            (
                "tcp://irc.example.org:*",
                "irc.example.org, by TCP at any port",
            ),
            (
                "udp://*.example.org:53",
                "every name below example.org, by UDP at port 53",
            ),
            (
                "tcp://*.example.org:*",
                "every name below example.org, by TCP at any port",
            ),
            ("tcp://[2001:db8::1]:80", "[2001:db8::1], by TCP at port 80"),
            (
                "udp://*:53",
                "every computer on the internet, by UDP at port 53",
            ),
        ] {
            let said = in_words(&format!("network {asked}"));
            assert_eq!(said, format!("connect to {words}"));
        }
        for asked in ALL_OF_THE_INTERNET {
            assert!(in_words(asked).starts_with("connect to every "), "{asked}");
        }
        let unknown = in_words("root\u{1b}[2J");
        assert!(unknown.contains("does not know") && !unknown.contains('\u{1b}'));
    }

    #[test]
    fn the_owner_is_shown_all_of_it_and_what_is_new() {
        let plugin = ListedPlugin {
            info: v2::PluginInfo {
                id: "org.example.music".to_owned(),
                name: "Mu\u{202e}sic".to_owned(),
                version: "1.0.0".to_owned(),
                publisher: "Example".to_owned(),
                capabilities: vec!["voice-play".to_owned(), "chat-read".to_owned()],
                unapproved: vec!["chat-read".to_owned()],
                ..Default::default()
            },
            settings: Vec::new(),
        };
        let text = asks_for(&plugin);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(!lines[0].contains('\u{202e}'));
        assert!(lines[1].contains("play sound") && !lines[1].contains("not approved"));
        assert!(lines[2].contains("read all messages") && lines[2].contains("not approved"));

        let mut plugin = plugin;
        plugin.info.capabilities = ALL_OF_THE_INTERNET.map(str::to_owned).into();
        let all = "That is all of the internet.";
        assert!(asks_for(&plugin).contains(all));
        plugin.info.capabilities.pop();
        assert!(!asks_for(&plugin).contains(all));
    }
}
