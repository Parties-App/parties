//! Plugins.

use core::fmt::Write as _;

use parties_core::{RequestError, TransferError};
use parties_proto::plugins::{
    ListedPlugin, PluginListing, check_log, is_all_of_the_internet, listed,
};
use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::{
    self, PluginAbility, PluginAbilityKind, PluginReach, PluginSettingKind, PluginState,
    PluginTransport,
};

use super::{Run, Secrets};
use crate::ask::Asker;
use crate::command::{PackageFrom, PluginCommand, SetTo};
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

/// What adds the plugin with this id, out of a list that was just fetched.
fn adding(listing: PluginListing, id: &str) -> Result<v2::InstallIncludedPlugin, RequestError> {
    let mut included = listing.included.into_iter();
    let Some(included) = included.find(|included| included.id == id) else {
        return Err(if listing.is_reading_included {
            let message = "the server has just started and still reads the plugins it comes with: \
                           try again in a moment";
            RequestError::FailedPrecondition {
                message: message.to_owned(),
            }
        } else {
            RequestError::NotFound {
                message: format!("the server does not come with {id}, or has it already"),
            }
        });
    };
    let mut plugins = listing.plugins.into_iter();
    let installed = plugins.find(|plugin| plugin.info.id == id);
    Ok(v2::InstallIncludedPlugin {
        plugin_id: included.id,
        sha512: included.sha512,
        installed_sha512: installed.map_or_else(Default::default, |plugin| plugin.info.sha512),
    })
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

/// Where a plugin may connect to, in words. `None`: this program does not know
/// the way it goes there.
fn where_to(reach: &PluginReach) -> Option<String> {
    let host = visible(&reach.host);
    let by = match reach.transport() {
        PluginTransport::Unspecified => return None,
        PluginTransport::Http => {
            return Some(match (reach.host.is_empty(), reach.below) {
                (true, _) => "every web site".to_owned(),
                (false, true) => format!("every web site below {host}"),
                (false, false) => format!("the web site {host}"),
            });
        }
        PluginTransport::Tcp => "TCP",
        PluginTransport::Udp => "UDP",
    };
    let hosts = match (reach.host.is_empty(), reach.below) {
        (true, _) => "every computer on the internet".to_owned(),
        (false, true) => format!("every name below {host}"),
        (false, false) => host.into_owned(),
    };
    let port = match reach.port {
        0 => "any port".to_owned(),
        port => format!("port {port}"),
    };
    Some(format!("{hosts}, by {by} at {port}"))
}

/// Something a plugin asks for, in words. `None`: a newer server knows more
/// than this program.
fn known(ability: &PluginAbility) -> Option<String> {
    let words = match ability.kind() {
        PluginAbilityKind::Unspecified => return None,
        PluginAbilityKind::VoicePlay => "play sound in the voice channels it works in",
        PluginAbilityKind::VoiceListen => {
            "hear everybody who speaks in the voice channels it works in"
        }
        PluginAbilityKind::ChatPost => "write messages in the text channels it works in",
        PluginAbilityKind::ChatRead => "read all messages in the text channels it works in",
        PluginAbilityKind::Commands => {
            let names = ability.commands.iter();
            let names: Vec<String> = names.map(|name| format!("/{}", visible(name))).collect();
            return Some(format!(
                "offer commands in the text channels it works in: {}",
                names.join(", ")
            ));
        }
        PluginAbilityKind::Disk => {
            let mebibytes = ability.disk.div_ceil(1 << 20);
            return Some(format!("keep up to {mebibytes} MiB of files"));
        }
        PluginAbilityKind::Network => {
            let reach = ability.network.as_ref()?;
            return Some(format!("connect to {}", where_to(reach)?));
        }
    };
    Some(words.to_owned())
}

fn in_words(ability: &PluginAbility) -> String {
    known(ability).unwrap_or_else(|| {
        let written = visible(&ability.capability);
        format!("{written} (this program does not know what that is)")
    })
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
    for ability in &info.abilities {
        let new = if ability.approved {
            ""
        } else {
            "  (not approved yet)"
        };
        let _ = writeln!(text, "  - {}{new}", in_words(ability));
    }
    if info.abilities.is_empty() {
        text.push_str("  - nothing\n");
    }
    if is_all_of_the_internet(&info.abilities) {
        text.push_str("That is all of the internet.\n");
    }
    text
}

impl Run<'_> {
    async fn listing(&self) -> Result<PluginListing, CtlError> {
        let page = self.fetch(v2::ListPlugins::default()).await?;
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
        let listing = self.listing().await?;
        let mut plugins = listing.plugins.into_iter();
        plugins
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
                let listing = self.listing().await?;
                return Ok(Output::Plugins(PluginOutput::List(listing)));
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
            PluginCommand::Install {
                package: PackageFrom::Server { id, .. },
            } => {
                self.install_included(id).await?;
                id
            }
            PluginCommand::Install {
                package: PackageFrom::File(_),
            } => {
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

    /// Has the server install what it comes with, in place of what it has of the
    /// plugin now.
    async fn install_included(&self, id: &str) -> Result<(), CtlError> {
        let asked = adding(self.listing().await?, id)?;
        self.ask(asked).await?;
        Ok(())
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
    /// server refuses when it is another package by now.
    async fn approve(&self, id: &str, yes: bool, asker: &mut Asker<'_>) -> Result<(), CtlError> {
        let plugin = self.described(id).await?;
        asker.say(&asks_for(&plugin));
        if !yes && !asker.agreed("Allow it?")? {
            return Err(CtlError::Local("not approved; nothing changed".to_owned()));
        }
        self.ask(plugin.approval()).await?;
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

    fn ability(kind: PluginAbilityKind) -> PluginAbility {
        PluginAbility {
            kind: kind.into(),
            capability: "as\u{1b}[2J-written".to_owned(),
            ..PluginAbility::default()
        }
    }

    fn network(transport: PluginTransport, host: &str, below: bool, port: u32) -> PluginAbility {
        PluginAbility {
            network: Some(PluginReach {
                transport: transport.into(),
                host: host.to_owned(),
                below,
                port,
            }),
            ..ability(PluginAbilityKind::Network)
        }
    }

    #[test]
    fn everything_a_plugin_can_ask_for_is_said_in_words() {
        use PluginTransport::{Http, Tcp, Udp};
        for kind in [
            PluginAbilityKind::VoicePlay,
            PluginAbilityKind::VoiceListen,
            PluginAbilityKind::ChatPost,
            PluginAbilityKind::ChatRead,
        ] {
            assert!(known(&ability(kind)).is_some(), "{kind:?}");
        }
        let commands = PluginAbility {
            commands: vec!["play".to_owned(), "stop".to_owned()],
            ..ability(PluginAbilityKind::Commands)
        };
        assert!(in_words(&commands).ends_with("it works in: /play, /stop"));
        let disk = PluginAbility {
            disk: 500 << 20,
            ..ability(PluginAbilityKind::Disk)
        };
        assert_eq!(in_words(&disk), "keep up to 500 MiB of files");
        for (asked, words) in [
            (
                network(Http, "example.org", false, 0),
                "the web site example.org",
            ),
            (
                network(Http, "example.org", true, 0),
                "every web site below example.org",
            ),
            (network(Http, "", false, 0), "every web site"),
            (
                network(Tcp, "irc.example.org", false, 6697),
                "irc.example.org, by TCP at port 6697",
            ),
            (
                network(Tcp, "example.org", true, 0),
                "every name below example.org, by TCP at any port",
            ),
            (
                network(Udp, "", false, 53),
                "every computer on the internet, by UDP at port 53",
            ),
        ] {
            assert_eq!(in_words(&asked), format!("connect to {words}"));
        }
        // What a newer server says is shown as it is written there.
        for unknown in [
            ability(PluginAbilityKind::Unspecified),
            network(PluginTransport::Unspecified, "example.org", false, 0),
        ] {
            let words = in_words(&unknown);
            assert!(words.contains("-written") && words.contains("does not know"));
            assert!(!words.contains('\u{1b}'));
        }
    }

    /// A list of a server that has just started says nothing yet of what it
    /// comes with.
    #[test]
    fn what_is_not_listed_yet_is_not_said_to_be_missing() {
        let mut listing = PluginListing {
            is_reading_included: true,
            ..PluginListing::default()
        };
        let id = "org.example.quiz";
        let early = adding(listing.clone(), id);
        assert!(matches!(
            early,
            Err(RequestError::FailedPrecondition { .. })
        ));
        listing.is_reading_included = false;
        let none = adding(listing, id);
        assert!(matches!(none, Err(RequestError::NotFound { .. })));
    }

    #[test]
    fn the_owner_is_shown_all_of_it_and_what_is_new() {
        let approved = PluginAbility {
            approved: true,
            ..ability(PluginAbilityKind::VoicePlay)
        };
        let mut plugin = ListedPlugin {
            info: v2::PluginInfo {
                id: "org.example.music".to_owned(),
                name: "Mu\u{202e}sic".to_owned(),
                version: "1.0.0".to_owned(),
                publisher: "Example".to_owned(),
                abilities: vec![approved, ability(PluginAbilityKind::ChatRead)],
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

        let every = |transport| network(transport, "", false, 0);
        plugin.info.abilities = vec![
            every(PluginTransport::Http),
            every(PluginTransport::Tcp),
            every(PluginTransport::Udp),
        ];
        let all = "That is all of the internet.";
        assert!(asks_for(&plugin).contains(all));
        plugin.info.abilities[2] = network(PluginTransport::Udp, "", false, 53);
        assert!(!asks_for(&plugin).contains(all));
    }
}
