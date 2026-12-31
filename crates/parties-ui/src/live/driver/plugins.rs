//! The calls about the plugins of a party.

use parties_core::{Engine, Request, RequestError, SessionHandle};
use parties_proto::v2;

use super::super::effect::{NamedPlugin, Outcome, PluginAnswer, PluginAsk, PluginCall, PluginDone};
use super::Shared;
use crate::l10n::tag;

impl Shared {
    /// Runs a call about plugins. One about a session that is gone has failed.
    pub(super) async fn plugins(engine: &Engine, ask: PluginAsk) -> Outcome {
        let handle = Self::handle(engine, ask.session);
        let party = Party(handle.as_ref());
        let done = match ask.call {
            PluginCall::List(whom) => PluginDone::Listed(whom, party.list().await),
            PluginCall::Turn { plugin, on } => PluginDone::Turned {
                result: party.turn(&plugin, on).await,
                plugin,
                on,
            },
            PluginCall::TurnOff(asked) => PluginDone::TurnedOff {
                failed: party.turn_off(&asked).await,
                asked,
            },
            PluginCall::Approve {
                plugin,
                approval,
                turns_on,
            } => {
                let result = party.request(approval).await;
                let turned_on = match result.is_ok() && turns_on {
                    true => Some(party.turn(&plugin, true).await),
                    false => None,
                };
                PluginDone::Approved {
                    plugin,
                    result,
                    turned_on,
                }
            }
            PluginCall::SetChannels { plugin, channels } => {
                let set = v2::SetPluginChannels {
                    plugin_id: plugin.id.clone(),
                    channel_ids: channels.clone(),
                };
                PluginDone::ChannelsSet {
                    result: party.request(set).await,
                    plugin,
                    channels,
                }
            }
            PluginCall::Remove { plugin, keep_files } => {
                let remove = v2::RemovePlugin {
                    plugin_id: plugin.id.clone(),
                    keep_files,
                };
                PluginDone::Removed {
                    result: party.request(remove).await,
                    plugin,
                }
            }
        };
        Outcome::Plugins(Box::new(PluginAnswer {
            session: ask.session,
            done,
        }))
    }
}

/// The party of a session, as long as there is one.
struct Party<'a>(Option<&'a SessionHandle>);

impl Party<'_> {
    fn there(&self) -> Result<&SessionHandle, RequestError> {
        self.0.ok_or(RequestError::NoSuchSession)
    }

    async fn request<R: Request>(&self, request: R) -> Result<(), RequestError> {
        self.there()?.request(request).await.map(|_| ())
    }

    /// The plugins, in the language the window is in.
    async fn list(&self) -> Result<parties_core::PluginList, RequestError> {
        let language = tag(parties_l10n::language());
        self.there()?.list_plugins(language).await
    }

    async fn turn(&self, plugin: &NamedPlugin, on: bool) -> Result<(), RequestError> {
        let enable = v2::EnablePlugin {
            plugin_id: plugin.id.clone(),
            enabled: on,
        };
        self.request(enable).await
    }

    /// Turns plugins off one after the other: many at once would be more
    /// than a party takes. Gives the first that failed, and tries none after
    /// it.
    async fn turn_off(&self, plugins: &[NamedPlugin]) -> Option<(usize, RequestError)> {
        for (place, plugin) in plugins.iter().enumerate() {
            if let Err(error) = self.turn(plugin, false).await {
                return Some((place, error));
            }
        }
        None
    }
}
