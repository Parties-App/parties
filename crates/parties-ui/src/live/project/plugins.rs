//! The page of the plugins: the list, the one that was chosen, and the dialog
//! about it.
//!
//! Every text of a plugin comes from its maker, by way of a server that may
//! say anything. [`Said`](self::said) is what is left of one.

mod abilities;
mod adding;
mod channels;
mod said;
mod settings;
mod stands;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::sync::Arc;

use parties_perm::Permissions;
use parties_proto::plugins::{ListedPlugin, turned_all_off};
use parties_proto::v2::{self, PluginCause, PluginState};

pub(in crate::live) use self::abilities::knows_all;
pub(in crate::live) use self::adding::{
    adds, asked_anew_notice, dialog, name_in, next, not_added_notice,
};
pub(in crate::live) use self::channels::channel_id;
pub(in crate::live) use self::said::plugin_name;
use self::said::{line, words};
pub(in crate::live) use self::settings::{roles_in, roles_to_choose, settings, without_gone};
use super::super::source::PartyData;
use super::super::text;
use super::super::view::{HeldPlugin, PluginWish, PluginsPage};
use super::party::PartyView;
use crate::model::{
    PartyPlugins, PluginApproval, PluginChannel, PluginChannels, PluginDetail, PluginDialog,
    PluginHead, PluginRemoval, PluginRow, PluginsOffer, PluginsState, Press,
};
use crate::msg;

/// Whether the server still reads the plugin: nothing of it can be changed.
pub(in crate::live) fn is_checking(info: &v2::PluginInfo) -> bool {
    info.state() == PluginState::Checking
}

/// Whether the channels of a plugin can be chosen: there is a package, and
/// the server has read it. Without one it refuses every channel.
pub(in crate::live) fn takes_channels(info: &v2::PluginInfo) -> bool {
    !matches!(
        info.state(),
        PluginState::Checking | PluginState::Unreadable | PluginState::InstallAgain
    )
}

/// Whether the switch of a plugin does something: as for its channels, and
/// nothing waits for approval.
pub(in crate::live) fn turns(info: &v2::PluginInfo) -> bool {
    takes_channels(info) && info.state() != PluginState::NeedsApproval
}

/// Whether the owner can approve a plugin: it asks, and the page says what
/// for, all of which this version knows.
pub(in crate::live) fn approves(info: &v2::PluginInfo) -> bool {
    info.state() == PluginState::NeedsApproval && said::is_read(info) && knows_all(&info.abilities)
}

/// Whether the server turned a plugin off with all the others.
pub(in crate::live) fn is_off_with_all(info: &v2::PluginInfo) -> bool {
    info.cause() == PluginCause::EndedOften
}

/// Whether the user can let everybody use activities.
pub(in crate::live) fn allows_everybody(data: &PartyData) -> bool {
    nobody_may(data)
        && data.may(Permissions::MANAGE_ROLES)
        && data.may(Permissions::USE_ACTIVITIES)
        && data.roles.contains(data.everyone_role_id)
}

/// Whether no role lets anybody use activities, but for administrators. What a
/// channel allows by itself is not looked at, and the notice says so.
fn nobody_may(data: &PartyData) -> bool {
    let mut roles = data.roles.values();
    !roles.any(|role| role.permissions & Permissions::USE_ACTIVITIES.bits() != 0)
}

/// The page of the plugins of the party in front.
pub(super) fn plugins(party: &PartyView<'_>) -> Arc<PartyPlugins> {
    let held = party.view.admin.plugins.page.as_ref();
    let Some(page) = held.filter(|page| page.session == party.session) else {
        return Arc::default();
    };
    let list = page.list.as_deref();
    let is_owner = party.data.owned();
    let rows = list.unwrap_or_default().iter().map(|held| {
        let (stands, tone) = stands::stands(held, is_owner, party.now_ms);
        PluginRow {
            id: held.plugin.info.id.clone(),
            name: plugin_name(&held.plugin.info),
            icon: party
                .data
                .plugin_icons
                .picture_of(&held.plugin.info.id)
                .icon,
            stands,
            tone,
        }
    });
    Arc::new(PartyPlugins {
        state: match list {
            Some(_) => PluginsState::Ready,
            None if page.failed => PluginsState::Failed,
            None => PluginsState::Loading,
        },
        rows: rows.collect(),
        chosen: page.shown().map(|held| detail(party, held)),
        is_owner,
        adds: adds(&party.view.admin.plugins, party.session),
        on_its_way: (party.view.admin.plugins.adding.of(party.session))
            .and_then(adding::on_its_way),
        all_off: all_off(party, page),
        nobody_may: allow_everybody(party, list.is_some()),
    })
}

/// "Leave the rest off", for as long as one of them has nothing under way.
fn all_off(party: &PartyView<'_>, page: &PluginsPage) -> PluginsOffer {
    let list = page.list.iter().flatten();
    let mut waiting = list
        .map(|held| &held.plugin)
        .filter(|plugin| turned_all_off(core::slice::from_ref(plugin)));
    let plugins = &party.view.admin.plugins;
    let rests =
        |plugin: &ListedPlugin| (plugins.under_way(party.session, &plugin.info.id)).is_none();
    match waiting.next() {
        None => PluginsOffer::None,
        Some(first) if rests(first) || waiting.any(rests) => PluginsOffer::Offered,
        Some(_) => PluginsOffer::UnderWay,
    }
}

fn allow_everybody(party: &PartyView<'_>, is_ready: bool) -> PluginsOffer {
    if !is_ready || !nobody_may(party.data) {
        PluginsOffer::None
    } else if !allows_everybody(party.data) {
        PluginsOffer::Said
    } else if party.view.admin.saves.of_a_role(party.party) {
        PluginsOffer::UnderWay
    } else {
        PluginsOffer::Offered
    }
}

/// The channels the switches of a plugin say, of those the party gave.
fn channels_of(party: &PartyView<'_>, info: &v2::PluginInfo) -> BTreeSet<u64> {
    let wished = party.view.admin.plugins.wished(party.session, &info.id);
    wished.map_or_else(|| info.channel_ids.iter().copied().collect(), Clone::clone)
}

fn detail(party: &PartyView<'_>, held: &HeldPlugin) -> PluginDetail {
    let info = &held.plugin.info;
    let is_owner = party.data.owned();
    let under_way = (party.view.admin.plugins).under_way(party.session, &info.id);
    let on = channels_of(party, info);
    PluginDetail {
        id: info.id.clone(),
        name: plugin_name(info),
        icon: party.data.plugin_icons.picture_of(&info.id).icon,
        summary: words(&info.summary),
        version: version(info),
        head: head(&held.plugin, is_owner, under_way),
        notices: stands::notices(held, is_owner, party.now_ms),
        abilities: said::is_read(info)
            .then(|| abilities::abilities(&info.abilities, info.is_update)),
        settings: settings(
            &party.view.admin.plugins,
            party.party,
            (party.session, party.data),
            held,
        ),
        channels: channels::named(party.data, &on, info.works_elsewhere),
        channels_open: takes_channels(info),
        uses: uses(info),
        removes: is_owner.then(|| !is_checking(info) && under_way.is_none()),
    }
}

fn head(plugin: &ListedPlugin, is_owner: bool, under_way: Option<PluginWish>) -> PluginHead {
    let info = &plugin.info;
    let press = |acts: bool| match (acts, under_way) {
        (_, Some(_)) => Press::Waits,
        (true, None) => Press::Acts,
        (false, None) => Press::Rests,
    };
    if info.state() != PluginState::NeedsApproval {
        return PluginHead::Switch {
            on: match under_way {
                Some(PluginWish::Turn(on)) => on,
                _ => info.enabled,
            },
            press: press(turns(info)),
        };
    }
    if !is_owner {
        return PluginHead::Nothing;
    }
    let shown = plugin.approval();
    PluginHead::Approve {
        approval: PluginApproval {
            plugin: shown.plugin_id,
            version: shown.version,
            capabilities: shown.capabilities,
            sha512: shown.sha512.to_vec(),
        },
        turns_on: !info.is_update,
        press: press(approves(info)),
    }
}

/// "Version 1.2.0, made by Night Shift."
fn version(info: &v2::PluginInfo) -> String {
    let (version, publisher) = (line(&info.version), line(&info.publisher));
    match (version.is_empty(), publisher.is_empty()) {
        (true, _) => String::new(),
        (false, true) => msg::plugins_about_version(&version),
        (false, false) => msg::plugins_about(&version, &publisher),
    }
}

fn uses(info: &v2::PluginInfo) -> String {
    let memory = info.usage.as_ref().map(|usage| text::size(usage.memory));
    let files = info.folder_size.map(text::size);
    match (memory, files) {
        (Some(memory), Some(files)) => msg::plugins_uses_both(&memory, &files),
        (Some(memory), None) => msg::plugins_uses_memory(&memory),
        (None, Some(files)) => msg::plugins_uses_files(&files),
        (None, None) => msg::plugins_uses_unknown().to_owned(),
    }
}

/// "Where a plugin works", as things are now. A channel that is `shown`
/// already stays, for as long as the party has it.
pub(in crate::live) fn channels_dialog(
    data: &PartyData,
    info: &v2::PluginInfo,
    wished: Option<&BTreeSet<u64>>,
    shown: &[PluginChannel],
) -> PluginDialog {
    let on = wished.map_or_else(|| info.channel_ids.iter().copied().collect(), Clone::clone);
    PluginDialog::Channels(PluginChannels {
        plugin: info.id.clone(),
        name: plugin_name(info),
        channels: channels::offered(data, info, &on, shown),
        elsewhere: info.works_elsewhere,
    })
}

/// "Remove Music?"
pub(in crate::live) fn removal_dialog(info: &v2::PluginInfo) -> PluginRemoval {
    PluginRemoval {
        plugin: info.id.clone(),
        name: plugin_name(info),
        files: info.folder_size.map(text::size),
        keep_files: true,
        removing: false,
    }
}
