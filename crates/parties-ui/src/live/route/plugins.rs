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
//! when the page is left meanwhile or another party comes to the front. So is
//! a plugin that is added from a file ([`adding`]).

use std::collections::BTreeSet;

use parties_perm::Permissions;
use parties_proto::v2::{self, PluginInfo};

use super::super::effect::{
    Effect, NamedPlugin, PartyRequest, PluginAnswer, PluginAsk, PluginCall, PluginDone,
    SettingsSave, Then,
};
use super::super::project::plugins::{
    allows_everybody, approves, channel_id, channels_dialog, is_checking, is_off_with_all,
    plugin_name, removal_dialog, takes_channels, turns,
};
use super::super::source::{PartyData, SessionKey, SessionSource, Sources};
use super::super::text;
use super::super::view::{PluginWish, ViewState, WishAnswered};
use super::{activities, ask, front};
use crate::commands::PluginCommand;
use crate::model::{
    AdminChannel, PartySettingsPage, PluginApproval, PluginChannel, PluginDialog, PluginRemoval,
    Prompt, RoleId, View,
};
use crate::msg;

pub(super) mod adding;
pub(super) mod settings;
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
    now_ms: i64,
) -> Vec<Effect> {
    let Some((party, session)) = open_page(view, sources) else {
        return Vec::new();
    };
    let key = session.key;
    adding::follow_owners(view, sources);
    let done = match command {
        PluginCommand::Load => {
            // The upkeep of this turn asks.
            if let Some(page) = &mut view.admin.plugins.page {
                page.load();
            }
            None
        }
        PluginCommand::Select(id) => {
            view.admin.plugins.choose(&id);
            // The plugin that was just added does not take its place.
            view.admin.plugins.adding.take_added(key);
            None
        }
        PluginCommand::Turn { plugin, on } => turn(view, key, &plugin, on),
        PluginCommand::Approve { approval, turns_on } => approve(view, session, approval, turns_on),
        PluginCommand::ChooseChannels(id) => {
            if let Some(dialog) = channels(view, session, &id, &[]) {
                view.prompt = Some(dialog);
            }
            None
        }
        PluginCommand::SetChannel { channel, on } => set_channel(view, session, channel, on),
        PluginCommand::TurnSetting { .. }
        | PluginCommand::OpenChoices(_)
        | PluginCommand::ChooseRoles(_)
        | PluginCommand::ReplaceSecret(_)
        | PluginCommand::LeaveSetting(_)
        | PluginCommand::SaveSettings(_)
        | PluginCommand::ResetSettings(_) => settings::route(view, session, command),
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
        PluginCommand::AddFromFile => adding::add_from_file(view, session),
        PluginCommand::ApproveFile(number) => adding::approve(view, key, number),
        PluginCommand::StopAdding(number) => {
            adding::stop(view, key, number);
            None
        }
        PluginCommand::AddAgain(number) => adding::again(view, session, number, now_ms),
        PluginCommand::ChooseAnotherFile(number) => adding::choose_another(view, key, number),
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

/// The dialog of the channels of a plugin, as things are now, with the rows
/// that are `shown` already.
fn channels(
    view: &ViewState,
    session: &SessionSource,
    id: &str,
    shown: &[PluginChannel],
) -> Option<Prompt> {
    let info = plugin(view, id).filter(|info| takes_channels(info))?;
    let wished = view.admin.plugins.wished(session.key, id);
    let dialog = channels_dialog(&session.data, info, wished, shown);
    Some(Prompt::Plugin(dialog))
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
    let channels = plugins.set_channels(session.key, &plugin, channels)?;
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
        // Its buttons say which file they are for.
        PluginDialog::Add(_) | PluginDialog::NotAdded(_) => None,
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
    view.admin.plugins.follow_sessions(sources);
    adding::follow_owners(view, sources);
    let Some((_, session)) = open_page(view, sources) else {
        view.admin.plugins.leave_page();
        if matches!(view.prompt, Some(Prompt::Plugin(_))) {
            view.prompt = None;
        }
        settings::close(view);
        adding::upkeep(view, None);
        return Vec::new();
    };
    let awake = view.shown && session.data.connection.is_connected();
    let plugins = &mut view.admin.plugins;
    if (plugins.page.as_ref()).is_none_or(|page| page.session != session.key) {
        plugins.open_page(session.key);
    }
    let asked = plugins.follow(awake, &session.data.plugins.running);
    dialog_upkeep(view, session);
    settings::upkeep(view, session);
    adding::upkeep(view, Some(session));
    asked
        .map(|ask| Effect::Plugins(Box::new(ask)))
        .into_iter()
        .collect()
}

fn dialog_upkeep(view: &mut ViewState, session: &SessionSource) {
    let Some(Prompt::Plugin(dialog)) = &view.prompt else {
        return;
    };
    match dialog {
        PluginDialog::Channels(open) => {
            view.prompt = channels(view, session, &open.plugin, &open.channels);
        }
        PluginDialog::Remove(removal) => {
            let id = &removal.plugin;
            let removal = plugin(view, id).map(|info| PluginRemoval {
                keep_files: removal.keep_files,
                removing: view.admin.plugins.under_way(session.key, id) == Some(PluginWish::Remove),
                ..removal_dialog(info)
            });
            view.prompt = removal.map(|removal| Prompt::Plugin(PluginDialog::Remove(removal)));
        }
        PluginDialog::Add(_) | PluginDialog::NotAdded(_) => {}
    }
}

/// What the party answered. What it did not do is said wherever the user is
/// by now, unless nobody waits for it any more.
pub(super) fn settle(
    view: &mut ViewState,
    sources: &Sources,
    answer: PluginAnswer,
    now_ms: i64,
) -> Vec<Effect> {
    let PluginAnswer { session, done } = answer;
    let plugins = &mut view.admin.plugins;
    let refused = match done {
        PluginDone::Listed(number, result) => {
            plugins.listed(session, number, result.ok(), now_ms);
            None
        }
        PluginDone::Adding(number, done) => {
            return adding::settle(view, session, number, done, now_ms);
        }
        PluginDone::ActivityStarted(ask, result) => {
            activities::started(view, sources, &ask, result, now_ms);
            return Vec::new();
        }
        PluginDone::ActivityEnded(end, result) => {
            activities::ended(view, session, &end, result, now_ms);
            return Vec::new();
        }
        PluginDone::Configured {
            plugin,
            save,
            result,
        } => {
            settings::settle(view, session, (plugin, save), result, now_ms);
            return Vec::new();
        }
        PluginDone::Turned { plugin, on, result } => {
            let is_waited_for = plugins.answered(session, &plugin.id, result.is_ok());
            let failed = if on {
                msg::failed_turn_on_plugin(&plugin.name)
            } else {
                msg::failed_turn_off_plugin(&plugin.name)
            };
            let error = result.err().filter(|_| is_waited_for);
            error.map(|error| (failed, error))
        }
        PluginDone::TurnedOff { asked, failed } => {
            let taken = failed.as_ref().map_or(asked.len(), |(place, _)| *place);
            let mut is_waited_for = false;
            for (place, plugin) in asked.iter().enumerate() {
                is_waited_for |= plugins.answered(session, &plugin.id, place < taken);
            }
            failed.filter(|_| is_waited_for).and_then(|(place, error)| {
                let plugin = asked.get(place)?;
                Some((msg::failed_turn_off_plugin(&plugin.name), error))
            })
        }
        PluginDone::Approved {
            plugin,
            result,
            turned_on,
        } => {
            let is_waited_for = plugins.answered(session, &plugin.id, result.is_ok());
            let refused = match (result, turned_on) {
                (Err(error), _) => Some((msg::failed_approve_plugin(&plugin.name), error)),
                (Ok(()), Some(Err(error))) => {
                    Some((msg::failed_turn_on_plugin(&plugin.name), error))
                }
                (Ok(()), Some(Ok(())) | None) => None,
            };
            refused.filter(|_| is_waited_for)
        }
        PluginDone::ChannelsSet {
            plugin,
            channels,
            result,
        } => {
            let taken = result.is_ok().then_some(channels.as_slice());
            match plugins.channels_answered(session, &plugin.id, taken) {
                WishAnswered::Newer(channels) => {
                    let source = sources.sessions.iter().find(|one| one.key == session);
                    let send = |source: &SessionSource| {
                        send_channels(&source.data, session, plugin, &channels)
                    };
                    // Without a session the upkeep of this turn ends the wish.
                    return source.map(send).unwrap_or_default();
                }
                WishAnswered::Over => {
                    let failed = msg::failed_save_plugin_channels(&plugin.name);
                    result.err().map(|error| (failed, error))
                }
                WishAnswered::Nobodys => None,
            }
        }
        PluginDone::Removed { plugin, result } => {
            let is_waited_for = plugins.answered(session, &plugin.id, result.is_ok());
            let failed = msg::failed_remove_plugin(&plugin.name);
            let error = result.err().filter(|_| is_waited_for);
            error.map(|error| (failed, error))
        }
    };
    if let Some((failed, error)) = refused {
        view.failed(text::refused(&failed, &error), now_ms);
    }
    Vec::new()
}
