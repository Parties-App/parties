//! The page of the plugins of a party.
//!
//! The list is asked for when the page comes into view, every ten seconds
//! while it is, after every change that was answered, and when a plugin
//! begins, ends or goes; one at a time, and once more when any of that came
//! while one was on its way. Nothing is asked while nobody can see the page or
//! the party cannot be reached.
//!
//! A change is asked for once: what is under way for a plugin is held until
//! the party answered and a list says what came of it (`PluginsView`), also
//! when the page is left meanwhile.

use std::collections::BTreeSet;

use parties_perm::Permissions;
use parties_proto::v2::{self, PluginInfo};

use super::super::effect::{
    Effect, NamedPlugin, PartyRequest, PluginAnswer, PluginAsk, PluginCall, PluginDone,
    SettingsSave, Then,
};
use super::super::project::plugins::{
    allows_everybody, approves, channel_id, channels_dialog, is_checking, is_off_with_all,
    plugin_name, removal_dialog, turns,
};
use super::super::source::{PartyData, SessionKey, SessionSource, Sources};
use super::super::text;
use super::super::view::{PluginWish, ViewState};
use super::{ask, front};
use crate::commands::PluginCommand;
use crate::model::{
    AdminChannel, PartySettingsPage, PluginApproval, PluginDialog, PluginRemoval, Prompt, RoleId,
    View,
};
use crate::msg;

#[cfg(test)]
mod tests;

fn call(session: SessionKey, call: PluginCall) -> Vec<Effect> {
    vec![Effect::Plugins(Box::new(PluginAsk { session, call }))]
}

fn named(info: &PluginInfo) -> NamedPlugin {
    NamedPlugin {
        id: info.id.clone(),
        name: plugin_name(info),
    }
}

/// A plugin of the open page.
fn plugin<'a>(view: &'a ViewState, id: &str) -> Option<&'a PluginInfo> {
    let page = view.admin.plugins.page.as_ref()?;
    page.plugin(id).map(|held| &held.plugin.info)
}

pub(super) fn route(
    view: &mut ViewState,
    sources: &Sources,
    command: PluginCommand,
) -> Vec<Effect> {
    let Some((party, session)) = open_page(view, sources) else {
        return Vec::new();
    };
    let key = session.key;
    let done = match command {
        PluginCommand::Load => {
            // The upkeep of this turn asks.
            if let Some(page) = &mut view.admin.plugins.page {
                page.load();
            }
            None
        }
        PluginCommand::Select(id) => {
            if plugin(view, &id).is_some()
                && let Some(page) = &mut view.admin.plugins.page
            {
                page.chosen = Some(id);
            }
            None
        }
        PluginCommand::Turn { plugin, on } => turn(view, key, &plugin, on),
        PluginCommand::Approve { approval, turns_on } => approve(view, session, approval, turns_on),
        PluginCommand::ChooseChannels(id) => {
            if let Some(dialog) = channels(view, session, &id) {
                view.prompt = Some(dialog);
            }
            None
        }
        PluginCommand::SetChannel { channel, on } => set_channel(view, session, channel, on),
        PluginCommand::AskRemove(id) => {
            let info = plugin(view, &id).filter(|info| !is_checking(info));
            let rests = view.admin.plugins.under_way(key, &id).is_none();
            if let Some(info) = info.filter(|_| rests && session.data.owned()) {
                view.prompt = Some(Prompt::Plugin(PluginDialog::Remove(removal_dialog(info))));
            }
            None
        }
        PluginCommand::KeepFiles(keep) => {
            if let Some(Prompt::Plugin(PluginDialog::Remove(removal))) = &mut view.prompt
                && !removal.removing
            {
                removal.keep_files = keep;
            }
            None
        }
        PluginCommand::LeaveRestOff => leave_rest_off(view, key),
        PluginCommand::AllowEverybody => allow_everybody(view, party, session),
    };
    done.unwrap_or_default()
}

/// The party whose plugins are on show: the page is open, and the user may
/// see it.
fn open_page<'a>(view: &ViewState, sources: &'a Sources) -> Option<(u64, &'a SessionSource)> {
    let is_open = view.onboarding.is_none()
        && matches!(view.view, View::Party(_))
        && view.party_settings == Some(PartySettingsPage::Plugins);
    let front = front(view, sources).filter(|_| is_open)?;
    front.1.data.manages_plugins().then_some(front)
}

fn turn(view: &mut ViewState, session: SessionKey, id: &str, on: bool) -> Option<Vec<Effect>> {
    let plugin = named(plugin(view, id).filter(|info| turns(info))?);
    let begins = (view.admin.plugins).begin(session, id, PluginWish::Turn(on));
    begins.then(|| call(session, PluginCall::Turn { plugin, on }))
}

/// Approves what was shown, and not what the party may have by now: it says
/// so when that is something else.
fn approve(
    view: &mut ViewState,
    session: &SessionSource,
    shown: PluginApproval,
    turns_on: bool,
) -> Option<Vec<Effect>> {
    let info = plugin(view, &shown.plugin).filter(|info| approves(info))?;
    let plugin = named(info);
    let begins = session.data.owned()
        && (view.admin.plugins).begin(session.key, &shown.plugin, PluginWish::Approve);
    begins.then(|| {
        let approval = v2::ApprovePlugin {
            plugin_id: shown.plugin,
            version: shown.version,
            capabilities: shown.capabilities,
            sha512: shown.sha512.into(),
        };
        let approve = PluginCall::Approve {
            plugin,
            approval,
            turns_on,
        };
        call(session.key, approve)
    })
}

/// The dialog of the channels of a plugin, as things are now.
fn channels(view: &ViewState, session: &SessionSource, id: &str) -> Option<Prompt> {
    let info = plugin(view, id).filter(|info| !is_checking(info))?;
    let wished = view.admin.plugins.wished(session.key, id);
    Some(Prompt::Plugin(channels_dialog(&session.data, info, wished)))
}

/// A switch of the dialog of the channels: it takes effect at once, together
/// with those pressed before it.
fn set_channel(
    view: &mut ViewState,
    session: &SessionSource,
    channel: AdminChannel,
    on: bool,
) -> Option<Vec<Effect>> {
    let Some(Prompt::Plugin(PluginDialog::Channels(dialog))) = &view.prompt else {
        return None;
    };
    let id = channel_id(channel);
    if !dialog.channels.iter().any(|row| row.channel == channel) {
        return None;
    }
    let info = plugin(view, &dialog.plugin)?;
    let plugin = named(info);
    let wished = view.admin.plugins.wished(session.key, &plugin.id);
    let mut channels =
        wished.map_or_else(|| info.channel_ids.iter().copied().collect(), Clone::clone);
    let changes = match on {
        true => channels.insert(id),
        false => channels.remove(&id),
    };
    if !changes {
        return None;
    }
    let plugins = &mut view.admin.plugins;
    let channels = plugins.set_channels(session.key, plugin.clone(), channels)?;
    Some(send_channels(&session.data, session.key, plugin, &channels))
}

/// Asks for the channels a plugin is to work in. The party takes all of them
/// or none, and none when it does not have one: a channel that was deleted
/// meanwhile is not named.
fn send_channels(
    data: &PartyData,
    session: SessionKey,
    plugin: NamedPlugin,
    channels: &BTreeSet<u64>,
) -> Vec<Effect> {
    let there = |id: &u64| data.channels.contains(*id);
    let channels = channels.iter().copied().filter(there).collect();
    call(session, PluginCall::SetChannels { plugin, channels })
}

/// "Remove" in its dialog, which stays until the party has answered.
pub(super) fn remove(
    view: &mut ViewState,
    sources: &Sources,
    mut dialog: PluginDialog,
) -> Vec<Effect> {
    let effects = match &mut dialog {
        PluginDialog::Channels(_) => return Vec::new(),
        PluginDialog::Remove(removal) => begin_removal(view, sources, removal),
    };
    view.prompt = Some(Prompt::Plugin(dialog));
    effects.unwrap_or_default()
}

fn begin_removal(
    view: &mut ViewState,
    sources: &Sources,
    removal: &mut PluginRemoval,
) -> Option<Vec<Effect>> {
    let (_, session) = open_page(view, sources)?;
    let plugin = named(plugin(view, &removal.plugin).filter(|info| !is_checking(info))?);
    let begins = session.data.owned()
        && (view.admin.plugins).begin(session.key, &plugin.id, PluginWish::Remove);
    if !begins {
        return None;
    }
    removal.removing = true;
    let keep_files = removal.keep_files;
    let remove = PluginCall::Remove { plugin, keep_files };
    Some(call(session.key, remove))
}

fn leave_rest_off(view: &mut ViewState, session: SessionKey) -> Option<Vec<Effect>> {
    let plugins = &mut view.admin.plugins;
    let list = plugins.page.as_ref()?.list.iter().flatten();
    let off = list
        .map(|held| &held.plugin.info)
        .filter(|info| is_off_with_all(info))
        .map(named);
    let off: Vec<NamedPlugin> = off.collect();
    let begins = |plugin: &NamedPlugin| plugins.begin(session, &plugin.id, PluginWish::Turn(false));
    let off: Vec<NamedPlugin> = off.into_iter().filter(begins).collect();
    (!off.is_empty()).then(|| call(session, PluginCall::TurnOff(off)))
}

/// Gives everybody the permission to use activities, as a save of the role
/// would: while another role is on its way there is no second one.
fn allow_everybody(
    view: &mut ViewState,
    party: u64,
    session: &SessionSource,
) -> Option<Vec<Effect>> {
    let data = &session.data;
    let everyone = data.roles.get(data.everyone_role_id)?;
    if !allows_everybody(data) || view.admin.saves.of_a_role(party) {
        return None;
    }
    let save = SettingsSave::Role(RoleId(everyone.id));
    let update = v2::UpdateRole {
        role_id: everyone.id,
        base_revision: everyone.revision,
        permissions: Some(everyone.permissions | Permissions::USE_ACTIVITIES.bits()),
        ..v2::UpdateRole::default()
    };
    view.admin.saves.begin(party, save);
    Some(vec![ask(
        party,
        session,
        PartyRequest::UpdateRole(update),
        msg::failed_allow_activities(),
        Then::Saved(save),
    )])
}

/// What the page and its dialog need after every turn: the list as the head of
/// this module says, and the dialog as things are now. Both go with the page,
/// and the dialog with its plugin.
pub(super) fn upkeep(view: &mut ViewState, sources: &Sources) -> Vec<Effect> {
    let Some((_, session)) = open_page(view, sources) else {
        view.admin.plugins.leave_page();
        if matches!(view.prompt, Some(Prompt::Plugin(_))) {
            view.prompt = None;
        }
        return Vec::new();
    };
    let awake = view.shown && session.data.connection.is_connected();
    let plugins = &mut view.admin.plugins;
    if (plugins.page.as_ref()).is_none_or(|page| page.session != session.key) {
        plugins.leave_page();
        plugins.open_page(session.key);
    }
    let asked =
        (plugins.page.as_mut()).and_then(|page| page.follow(awake, &session.data.plugins.running));
    dialog_upkeep(view, session);
    asked
        .map(|ask| Effect::Plugins(Box::new(ask)))
        .into_iter()
        .collect()
}

fn dialog_upkeep(view: &mut ViewState, session: &SessionSource) {
    let Some(Prompt::Plugin(dialog)) = &view.prompt else {
        return;
    };
    let id = dialog.plugin().to_owned();
    match dialog {
        PluginDialog::Channels(_) => view.prompt = channels(view, session, &id),
        PluginDialog::Remove(removal) => {
            let removal = plugin(view, &id).map(|info| PluginRemoval {
                keep_files: removal.keep_files,
                removing: view.admin.plugins.under_way(session.key, &id)
                    == Some(PluginWish::Remove),
                ..removal_dialog(info)
            });
            view.prompt = removal.map(|removal| Prompt::Plugin(PluginDialog::Remove(removal)));
        }
    }
}

/// What the party answered. What it did not do is said wherever the user is
/// by now.
pub(super) fn settle(
    view: &mut ViewState,
    sources: &Sources,
    answer: PluginAnswer,
    now_ms: i64,
) -> Vec<Effect> {
    let PluginAnswer { session, done } = answer;
    let plugins = &mut view.admin.plugins;
    let refused = match done {
        PluginDone::Listed(whom, result) => {
            plugins.listed(whom, result.ok(), now_ms);
            None
        }
        PluginDone::Turned { plugin, on, result } => {
            plugins.answered(session, &plugin.id, result.is_ok());
            let failed = if on {
                msg::failed_turn_on_plugin(&plugin.name)
            } else {
                msg::failed_turn_off_plugin(&plugin.name)
            };
            result.err().map(|error| (failed, error))
        }
        PluginDone::TurnedOff { asked, failed } => {
            let taken = failed.as_ref().map_or(asked.len(), |(place, _)| *place);
            for (place, plugin) in asked.iter().enumerate() {
                plugins.answered(session, &plugin.id, place < taken);
            }
            failed.and_then(|(place, error)| {
                let plugin = asked.get(place)?;
                Some((msg::failed_turn_off_plugin(&plugin.name), error))
            })
        }
        PluginDone::Approved {
            plugin,
            result,
            turned_on,
        } => {
            plugins.answered(session, &plugin.id, result.is_ok());
            match (result, turned_on) {
                (Err(error), _) => Some((msg::failed_approve_plugin(&plugin.name), error)),
                (Ok(()), Some(Err(error))) => {
                    Some((msg::failed_turn_on_plugin(&plugin.name), error))
                }
                (Ok(()), Some(Ok(())) | None) => None,
            }
        }
        PluginDone::ChannelsSet {
            plugin,
            channels,
            result,
        } => {
            let taken = result.is_ok().then_some(channels.as_slice());
            let newer = plugins.channels_answered(session, &plugin.id, taken);
            let data = sources.sessions.iter().find(|one| one.key == session);
            match (newer, data) {
                (Some(channels), Some(source)) => {
                    return send_channels(&source.data, session, plugin, &channels);
                }
                // The party is gone, and what was wished for it with it.
                (Some(_), None) => {
                    plugins.channels_answered(session, &plugin.id, None);
                }
                (None, _) => {}
            }
            let failed = msg::failed_save_plugin_channels(&plugin.name);
            result.err().map(|error| (failed, error))
        }
        PluginDone::Removed { plugin, result } => {
            plugins.answered(session, &plugin.id, result.is_ok());
            let failed = msg::failed_remove_plugin(&plugin.name);
            result.err().map(|error| (failed, error))
        }
    };
    if let Some((failed, error)) = refused {
        view.failed(text::refused(&failed, &error), now_ms);
    }
    Vec::new()
}
