//! The settings of the plugin on show.
//!
//! What is changed waits in a draft of the view until it is saved, all of it
//! in one request and nothing else. What the window can tell by itself it says
//! before it asks, with the check the party makes.

use std::collections::BTreeMap;

use parties_core::RequestError;
use parties_plugin_api::manifest::SettingKind;
use parties_proto::v2::PluginSettingFault;

use super::super::picks;
use super::{call, named};
use crate::commands::PluginCommand;
use crate::live::effect::{Effect, NamedPlugin, PluginCall, SaveNumber};
use crate::live::project::plugins::{roles_in, roles_to_choose, settings, without_gone};
use crate::live::source::{PartyData, SessionKey, SessionSource, Sources};
use crate::live::view::{NotSaved, ViewState};
use crate::live::{route::front, text};
use crate::model::{
    ListField, PickMark, PickPurpose, PickRow, Picker, PluginSettings, Prompt, SettingChange,
    SettingName, SettingText, SettingsUnsaved,
};
use crate::msg;

/// The settings of this plugin, if it is the one on show.
fn of_shown(view: &ViewState, session: &SessionSource, plugin: &str) -> Option<PluginSettings> {
    let plugins = &view.admin.plugins;
    let page = (plugins.page.as_ref()).filter(|page| page.session == session.key)?;
    let held = (page.shown()).filter(|held| held.plugin.info.id == plugin)?;
    let party = session.party.unwrap_or(0);
    settings(plugins, party, (session.key, &session.data), held)
}

/// As [`of_shown`], while they can be changed.
fn open(view: &ViewState, session: &SessionSource, plugin: &str) -> Option<PluginSettings> {
    of_shown(view, session, plugin).filter(|settings| !settings.rests)
}

/// What was pressed about the settings of a plugin.
pub(super) fn route(
    view: &mut ViewState,
    session: &SessionSource,
    command: PluginCommand,
) -> Option<Vec<Effect>> {
    match command {
        PluginCommand::TurnSetting { setting, on } => {
            put(view, session, &setting, SettingText::plain(on.to_string()));
        }
        PluginCommand::OpenChoices(setting) => open_choices(view, session, setting),
        PluginCommand::ChooseRoles(setting) => choose_roles(view, session, setting),
        PluginCommand::ReplaceSecret(setting) => {
            let settings = open(view, session, &setting.plugin)?;
            let row = settings.row(&setting.key)?;
            if row.text.is_secret() && row.is_set && !row.is_replaced {
                let plugins = &mut view.admin.plugins;
                let name = (setting.plugin.as_str(), setting.key.as_str());
                plugins.edit(name, |setting, draft| {
                    draft.set(setting, SettingText::secret(""));
                });
                plugins.send_to(&setting.key);
            }
        }
        PluginCommand::LeaveSetting(setting) => leave(view, session, &setting),
        PluginCommand::ResetSettings(plugin) => {
            of_shown(view, session, &plugin)?;
            view.admin.plugins.reset_draft();
        }
        PluginCommand::SaveSettings(plugin) => return save(view, session, &plugin),
        _ => {}
    }
    None
}

/// Puts a value into a setting: what the party has is no change.
fn put(view: &mut ViewState, session: &SessionSource, name: &SettingName, text: SettingText) {
    let settings = open(view, session, &name.plugin);
    let Some(row) = settings.as_ref().and_then(|open| open.row(&name.key)) else {
        return;
    };
    let plugins = &mut view.admin.plugins;
    plugins.edit((&name.plugin, &name.key), |setting, draft| {
        if *text == *row.saved {
            draft.put_back(setting, text);
        } else {
            draft.set(setting, text);
        }
    });
}

/// Says what is wrong with what stands in a field.
fn leave(view: &mut ViewState, session: &SessionSource, name: &SettingName) {
    let settings = open(view, session, &name.plugin);
    let Some(row) = settings.as_ref().and_then(|open| open.row(&name.key)) else {
        return;
    };
    let wrong = row.change().err();
    let plugins = &mut view.admin.plugins;
    plugins.edit((&name.plugin, &name.key), |_, draft| match wrong {
        Some(error) => draft.refuse(&name.key, error.fault()),
        None => draft.leave(&name.key),
    });
}

/// "Save changes". Nothing is asked while something is wrong: the first field
/// that is gets the keyboard.
fn save(view: &mut ViewState, session: &SessionSource, plugin: &str) -> Option<Vec<Effect>> {
    let settings = open(view, session, plugin).filter(|settings| !settings.saving)?;
    let mut changes = BTreeMap::new();
    let mut first_wrong = None;
    for row in &settings.rows {
        match row.change() {
            Ok(change) => {
                if row.is_wrong() {
                    first_wrong.get_or_insert(&row.key);
                }
                changes.extend(change.map(|change| (row.key.clone(), change)));
            }
            Err(error) => {
                first_wrong.get_or_insert(&row.key);
                let name = (plugin, row.key.as_str());
                (view.admin.plugins).edit(name, |_, draft| draft.refuse(&row.key, error.fault()));
            }
        }
    }
    if let Some(key) = first_wrong {
        view.admin.plugins.send_to(key);
        return None;
    }
    // It would change nothing, or is too much for one request.
    if !matches!(settings.unsaved(), Some(SettingsUnsaved::Change(_))) {
        return None;
    }
    let request = settings.request();
    let plugins = &mut view.admin.plugins;
    let shown = plugins.page.as_ref()?.plugin(plugin)?;
    let named = named(&shown.plugin.info);
    let change_of = |key: &str| -> Option<SettingChange> { changes.remove(key) };
    let save = plugins.save(session.key, plugin, change_of)?;
    let configure = PluginCall::Configure {
        plugin: named,
        save,
        changes: request.changes,
    };
    Some(call(session.key, configure))
}

fn open_choices(view: &mut ViewState, session: &SessionSource, name: SettingName) {
    let settings = open(view, session, &name.plugin);
    let row = settings.as_ref().and_then(|open| open.row(&name.key));
    let Some(SettingKind::Choice { choices, .. }) = row.map(|row| &row.kind) else {
        return;
    };
    let values = choices.iter().map(|choice| choice.value.clone()).collect();
    view.close_menus();
    view.open_list = Some(ListField::PluginSetting);
    view.admin.plugins.choosing = Some((name, values));
}

/// A choice from the list that is open, by its place.
pub(in crate::live::route) fn choose(view: &mut ViewState, sources: &Sources, index: usize) {
    view.open_list = None;
    let Some((name, values)) = view.admin.plugins.choosing.take() else {
        return;
    };
    let session = front(view, sources).map(|(_, session)| session);
    if let (Some(session), Some(value)) = (session, values.get(index)) {
        put(view, session, &name, SettingText::plain(value.as_str()));
    }
}

fn choose_roles(view: &mut ViewState, session: &SessionSource, name: SettingName) {
    let settings = open(view, session, &name.plugin);
    let Some(settings) = settings.filter(|_| view.prompt.is_none()) else {
        return;
    };
    let row = settings.row(&name.key);
    let Some(row) = row.filter(|row| row.kind == SettingKind::Roles) else {
        return;
    };
    let chosen: Vec<u64> = roles_in(&row.text).collect();
    let rows = roles_to_choose(&session.data)
        .into_iter()
        .map(|role| PickRow {
            id: role.id.0,
            detail: String::new(),
            mark: PickMark::Role(role.color),
            checked: chosen.contains(&role.id.0),
            locked: false,
            name: role.name,
        });
    let purpose = PickPurpose::SettingRoles {
        label: row.label.clone(),
        plugin_name: settings.name.clone(),
        setting: name,
    };
    picks::show(view, purpose, rows.collect());
}

/// "Done" in the dialog of the roles. What was chosen before stays in front,
/// in its order; a role the dialog did not show stays as it was.
pub(in crate::live::route) fn take_roles(
    view: &mut ViewState,
    session: &SessionSource,
    name: &SettingName,
    picker: &Picker,
) {
    let settings = open(view, session, &name.plugin);
    let Some(row) = settings.as_ref().and_then(|open| open.row(&name.key)) else {
        return;
    };
    let checked = picker.checked();
    let now: Vec<u64> = roles_in(&row.text).collect();
    let is_chosen = |id: &u64| {
        let was_shown = picker.rows.iter().any(|shown| shown.id == *id);
        let is_wanted = checked.contains(id) || (!was_shown && now.contains(id));
        is_wanted && session.data.roles.contains(*id)
    };
    let mut ids: Vec<u64> = Vec::new();
    for id in roles_in(&row.saved)
        .chain(now.iter().copied())
        .chain(checked.iter().copied())
    {
        if is_chosen(&id) && !ids.contains(&id) {
            ids.push(id);
        }
    }
    let ids: Vec<String> = ids.iter().map(u64::to_string).collect();
    put(view, session, name, SettingText::plain(ids.join(",")));
    leave(view, session, name);
}

/// What the settings need after every turn of an open page: a role that is
/// gone is chosen no more, and a dialog and a list go with their setting.
pub(super) fn upkeep(view: &mut ViewState, session: &SessionSource) {
    forget_gone_roles(view, &session.data);
    let asks = match &view.prompt {
        Some(Prompt::Pick(picker)) => match &picker.purpose {
            PickPurpose::SettingRoles { setting, .. } => Some(setting.clone()),
            _ => None,
        },
        _ => None,
    };
    if asks.is_some_and(|name| !is_open(view, session, &name, |kind| *kind == SettingKind::Roles)) {
        view.prompt = None;
    }
    if view.open_list != Some(ListField::PluginSetting) {
        view.admin.plugins.choosing = None;
        return;
    }
    let choosing = view.admin.plugins.choosing.clone();
    let stays = choosing.is_some_and(|(name, values)| {
        is_open(view, session, &name, |kind| match kind {
            SettingKind::Choice { choices, .. } => {
                choices.iter().map(|choice| &choice.value).eq(&values)
            }
            _ => false,
        })
    });
    if !stays {
        close(view);
    }
}

/// Whether this setting is on show, can be changed and `is` what it was.
fn is_open(
    view: &ViewState,
    session: &SessionSource,
    name: &SettingName,
    is: impl Fn(&SettingKind) -> bool,
) -> bool {
    let settings = open(view, session, &name.plugin);
    let row = settings.as_ref().and_then(|open| open.row(&name.key));
    row.is_some_and(|row| is(&row.kind))
}

/// Nothing hangs from a setting any more.
pub(super) fn close(view: &mut ViewState) {
    if view.open_list == Some(ListField::PluginSetting) {
        view.open_list = None;
    }
    view.admin.plugins.choosing = None;
    let is_ours = |prompt: &mut Prompt| {
        matches!(prompt, Prompt::Pick(picker)
            if matches!(picker.purpose, PickPurpose::SettingRoles { .. }))
    };
    view.prompt.take_if(is_ours);
}

fn forget_gone_roles(view: &mut ViewState, data: &PartyData) {
    let plugins = &mut view.admin.plugins;
    let Some(held) = plugins.page.as_ref().and_then(|page| page.shown()) else {
        return;
    };
    let plugin = held.plugin.info.id.clone();
    let listed = held.plugin.settings.iter();
    let of_roles = listed.filter(|one| SettingKind::of_listed(one) == Some(SettingKind::Roles));
    let keys: Vec<String> = of_roles.map(|setting| setting.key.clone()).collect();
    for key in keys {
        plugins.edit((&plugin, &key), |_, draft| {
            draft.without_roles(&key, |value| without_gone(data, value));
        });
    }
}

/// What the party answered to a save.
pub(super) fn settle(
    view: &mut ViewState,
    session: SessionKey,
    (plugin, save): (NamedPlugin, SaveNumber),
    result: Result<(), RequestError>,
    now_ms: i64,
) {
    let plugins = &mut view.admin.plugins;
    let error = match result {
        Ok(()) => return plugins.saved(session, &plugin.id, save),
        Err(error) => error,
    };
    // The setting is another one by now, or none: that is not the value.
    let is_another = matches!(
        error,
        RequestError::RefusedSetting {
            fault: PluginSettingFault::Unknown | PluginSettingFault::Kind,
            ..
        }
    );
    let about = match &error {
        RequestError::RefusedSetting { key, fault, .. } if !is_another => {
            Some((key.as_str(), *fault))
        }
        _ => None,
    };
    if plugins.not_saved(session, &plugin.id, save, about) != NotSaved::Unsaid {
        return;
    }
    let why = match is_another {
        true => RequestError::Conflict {
            message: String::new(),
        },
        false => error,
    };
    let failed = msg::failed_save_plugin_settings(&plugin.name);
    view.failed(text::refused(&failed, &why), now_ms);
}
