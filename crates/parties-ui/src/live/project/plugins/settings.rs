//! What can be set of a plugin, as its detail shows it.

use parties_plugin_api::manifest::SettingKind;
use parties_proto::v2::PluginSetting;

use super::super::super::source::{PartyData, SessionKey};
use super::super::super::view::{HeldPlugin, PluginsView, SettingsDraft, says_its_settings};
use super::super::role_list;
use super::is_checking;
use super::said::{line, plugin_name, words};
use crate::l10n::sentences;
use crate::model::{PartyId, PluginSettings, Role, RoleKind, SettingRow, SettingText, bounds};

/// The roles a setting can name: those the party has, without the owner, who
/// has none. Who holds them is left out: every setting has a copy of its own.
pub(in crate::live) fn roles_to_choose(data: &PartyData) -> Vec<Role> {
    let roles = role_list(data).into_iter();
    let roles = roles.filter(|role| role.kind != RoleKind::Owner);
    let without_holders = |role| Role {
        holders: Vec::new(),
        ..role
    };
    roles.map(without_holders).collect()
}

/// The roles of a value, each once, in its order.
pub(in crate::live) fn roles_in(value: &str) -> impl Iterator<Item = u64> + '_ {
    value.split(',').filter_map(|id| id.parse().ok())
}

/// The value without the roles the party does not have; `None` when it has
/// all of them.
pub(in crate::live) fn without_gone(data: &PartyData, value: &str) -> Option<String> {
    let is_there = |id: &u64| data.roles.contains(*id);
    if roles_in(value).all(|id| is_there(&id)) {
        return None;
    }
    let left: Vec<String> = (roles_in(value).filter(is_there))
        .map(|id| id.to_string())
        .collect();
    Some(left.join(","))
}

/// The settings of a plugin of the party of this session, with what is typed
/// into them. `None` when there is nothing to set.
pub(in crate::live) fn settings(
    view: &PluginsView,
    party: u64,
    (session, data): (SessionKey, &PartyData),
    held: &HeldPlugin,
) -> Option<PluginSettings> {
    let info = &held.plugin.info;
    let draft = view.draft(session, &info.id);
    let listed = &held.plugin.settings;
    let of_a_role = |setting: &PluginSetting| {
        matches!(SettingKind::of_listed(setting), Some(SettingKind::Roles))
    };
    // A list of them is made once, and only for a plugin that asks for some.
    let roles = match listed.iter().any(of_a_role) {
        true => roles_to_choose(data),
        false => Vec::new(),
    };
    let rows = listed
        .iter()
        .filter_map(|setting| row(data, &roles, setting, draft));
    let waiting = match says_its_settings(&held.plugin) {
        true => 0,
        false => draft.map_or(0, SettingsDraft::count),
    };
    let choosing = view.choosing.as_ref().map(|(name, _)| name);
    let choosing = choosing.filter(|name| name.plugin == info.id);
    let settings = PluginSettings {
        party: PartyId(party),
        plugin: info.id.clone(),
        name: plugin_name(info),
        rows: rows.collect(),
        waiting,
        rests: is_checking(info) || waiting > 0,
        saving: view.saves(session, &info.id),
        focus: view.focus().cloned(),
        choosing: choosing.map(|name| name.key.clone()),
    };
    (!settings.rows.is_empty() || waiting > 0).then_some(settings)
}

/// A sentence that another one follows.
fn closed(mut sentence: String) -> String {
    if sentence.ends_with(char::is_alphanumeric) {
        sentence.push('.');
    }
    sentence
}

/// A setting. One of a kind this version does not know is not shown.
fn row(
    data: &PartyData,
    roles: &[Role],
    setting: &PluginSetting,
    draft: Option<&SettingsDraft>,
) -> Option<SettingRow> {
    let mut kind = SettingKind::of_listed(setting)?;
    if let SettingKind::Choice { choices, .. } = &mut kind {
        for choice in choices {
            let label = line(&choice.label);
            choice.label = if label.is_empty() {
                line(&choice.value)
            } else {
                label
            };
        }
    }
    let is_secret = matches!(kind, SettingKind::Secret { .. });
    let gone = (kind == SettingKind::Roles)
        .then(|| without_gone(data, &setting.value))
        .flatten();
    let role_gone = gone.is_some();
    let saved = match gone {
        Some(left) => left,
        // A server that says one all the same is not shown.
        None if is_secret => String::new(),
        None => setting.value.clone(),
    };
    let drafted = draft.and_then(|draft| draft.of(&setting.key));
    let text = match drafted {
        Some(drafted) => drafted.text.clone(),
        None if is_secret => SettingText::secret(""),
        None => SettingText::plain(saved.as_str()),
    };
    let label = line(&setting.label);
    let chosen = |kind: &SettingKind| match kind {
        SettingKind::Roles => roles_in(&text)
            .filter_map(|id| roles.iter().find(|role| role.id.0 == id).cloned())
            .collect(),
        _ => Vec::new(),
    };
    Some(SettingRow {
        label: if label.is_empty() {
            line(&setting.key)
        } else {
            label
        },
        hint: match (words(&setting.hint), bounds(&kind)) {
            (hint, bounds) if bounds.is_empty() => hint,
            (hint, bounds) if hint.is_empty() => bounds,
            (hint, bounds) => sentences(&closed(hint), &bounds),
        },
        key: setting.key.clone(),
        roles: chosen(&kind),
        kind,
        saved,
        is_set: setting.is_set,
        is_missing: setting.is_missing,
        is_replaced: is_secret && setting.is_set && drafted.is_some(),
        text,
        role_gone,
        refused: drafted.and_then(|drafted| drafted.refused.clone()),
    })
}
