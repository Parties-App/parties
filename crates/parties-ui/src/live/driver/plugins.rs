//! The calls about the plugins of a party.

use std::sync::Arc;

use parties_core::{Engine, Request, RequestError, SessionHandle};
use parties_proto::v2;

use super::super::effect::{NamedPlugin, Outcome, PluginAnswer, PluginAsk, PluginCall, PluginDone};
use super::Shared;
use crate::l10n::tag;
use crate::view_model::ShellModel;

impl Shared {
    /// Runs a call about plugins. One about a session that is gone has failed.
    /// A step of one that is added from a file answers by itself.
    pub(super) async fn plugins(
        self: &Arc<Self>,
        model: &ShellModel,
        engine: &Engine,
        ask: PluginAsk,
    ) -> Option<Outcome> {
        let handle = Self::handle(engine, ask.session);
        let party = Party(handle.as_ref());
        let done = match ask.call {
            PluginCall::List(number) => PluginDone::Listed(number, party.list().await),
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
            PluginCall::Configure {
                plugin,
                save,
                changes,
            } => {
                let configure = v2::ConfigurePlugin {
                    plugin_id: plugin.id.clone(),
                    changes,
                };
                PluginDone::Configured {
                    result: party.request(configure).await,
                    plugin,
                    save,
                }
            }
            PluginCall::StartActivity(ask) => {
                let start = v2::StartActivity {
                    plugin_id: ask.plugin.clone(),
                    channel_id: ask.room,
                };
                let result = party.request(start).await;
                PluginDone::ActivityStarted(ask, result)
            }
            PluginCall::EndActivity(end) => {
                let activity_id = end.activity;
                let result = party.request(v2::EndActivity { activity_id }).await;
                PluginDone::ActivityEnded(end, result)
            }
            PluginCall::Adding(number, call) => {
                self.add_plugin(model, engine, ask.session, number, call);
                return None;
            }
        };
        Some(Outcome::Plugins(Box::new(PluginAnswer {
            session: ask.session,
            done,
        })))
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
        let turn = |plugin: NamedPlugin| async move { self.turn(&plugin, false).await };
        one_by_one(plugins, turn).await
    }
}

async fn one_by_one<Turned>(
    plugins: &[NamedPlugin],
    turn: impl Fn(NamedPlugin) -> Turned,
) -> Option<(usize, RequestError)>
where
    Turned: Future<Output = Result<(), RequestError>>,
{
    for (place, plugin) in plugins.iter().enumerate() {
        if let Err(error) = turn(plugin.clone()).await {
            return Some((place, error));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Turns three plugins off, of which this one fails. Gives those that
    /// were asked for, and what came of it.
    async fn turned_off(fails: Option<&str>) -> (Vec<String>, Option<(usize, RequestError)>) {
        let plugins = ["chess", "music", "poker"].map(|id| NamedPlugin {
            id: id.to_owned(),
            name: id.to_owned(),
        });
        let asked = RefCell::new(Vec::new());
        let turn = |plugin: NamedPlugin| {
            let result = match fails == Some(plugin.id.as_str()) {
                true => Err(RequestError::NoSuchSession),
                false => Ok(()),
            };
            asked.borrow_mut().push(plugin.id);
            core::future::ready(result)
        };
        let failed = one_by_one(&plugins, turn).await;
        (asked.into_inner(), failed)
    }

    #[tokio::test]
    async fn no_plugin_is_turned_off_after_the_first_that_failed() {
        let (asked, failed) = turned_off(Some("music")).await;
        assert_eq!(asked, ["chess", "music"]);
        assert_eq!(failed, Some((1, RequestError::NoSuchSession)));
        let (asked, failed) = turned_off(None).await;
        assert_eq!(asked, ["chess", "music", "poker"]);
        assert_eq!(failed, None);
    }
}
