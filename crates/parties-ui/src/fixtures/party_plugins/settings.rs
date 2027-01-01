//! What can be set of a plugin of the fixtures: one setting of each kind.

use parties_plugin_api::manifest::{Choice, SettingKind};

use super::{POKER, edit, glass_plugins};
use crate::{
    fixtures::{Pictures, party_admin},
    model::{
        PartyId, PluginSettings, RoleId, SettingRefused, SettingRow, SettingText, ShellState,
        bounds,
    },
};

/// A setting nobody gave a value: the plugin has `value` for it.
pub fn setting_row(
    key: &str,
    (label, hint): (&str, &str),
    kind: SettingKind,
    value: &str,
) -> SettingRow {
    let is_secret = matches!(kind, SettingKind::Secret { .. });
    let bounds = bounds(&kind);
    let hint = match (hint.is_empty(), bounds.is_empty()) {
        (_, true) => hint.to_owned(),
        (true, false) => bounds,
        (false, false) => crate::l10n::sentences(hint, &bounds),
    };
    SettingRow {
        key: key.to_owned(),
        label: label.to_owned(),
        hint,
        kind,
        saved: value.to_owned(),
        is_set: false,
        is_missing: false,
        text: if is_secret {
            SettingText::secret(value)
        } else {
            SettingText::plain(value)
        },
        is_replaced: false,
        roles: Vec::new(),
        role_gone: false,
        refused: None,
    }
}

fn choice(value: &str, label: &str) -> Choice {
    Choice {
        value: value.to_owned(),
        label: label.to_owned(),
    }
}

fn rows(state: &ShellState) -> Vec<SettingRow> {
    let number = SettingKind::Number {
        least: 10.0,
        most: 10_000.0,
        step: None,
        default: Some(1000.0),
    };
    let pace = SettingKind::Choice {
        choices: vec![
            choice("calm", "Calm"),
            choice("usual", "As usual"),
            choice("quick", "Quick"),
        ],
        default: Some("usual".to_owned()),
    };
    let roles = [
        party_admin::ROLE_ADMIN,
        party_admin::ROLE_MODERATOR,
        party_admin::ROLE_MEMBER,
    ];
    let list = &state.party_admin.roles;
    let chosen = |id: RoleId| list.get(id).cloned();
    let ids = roles.map(|id| id.0.to_string()).join(",");
    let secret = setting_row(
        "ranking",
        ("Key of the ranking", "From the page of your club."),
        SettingKind::Secret { most: 200 },
        "",
    );
    vec![
        setting_row(
            "table",
            ("Name of the table", "Stands over the cards."),
            SettingKind::Text {
                most: 40,
                default: Some("The green table".to_owned()),
            },
            "The green table",
        ),
        setting_row("chips", ("Chips to begin with", ""), number, "1000"),
        setting_row(
            "watching",
            (
                "Others may watch",
                "They see the cards on the table, and no others.",
            ),
            SettingKind::Toggle {
                default: Some(true),
            },
            "true",
        ),
        setting_row(
            "pace",
            ("Pace", "How long somebody may think."),
            pace,
            "usual",
        ),
        SettingRow {
            is_set: true,
            roles: roles.into_iter().filter_map(chosen).collect(),
            ..setting_row(
                "dealers",
                ("Who may open a table", "Without a role everybody may."),
                SettingKind::Roles,
                &ids,
            )
        },
        SettingRow {
            is_set: true,
            ..secret
        },
    ]
}

/// The page with a plugin that has a setting of each kind, all of them saved.
pub fn glass_plugin_settings(pictures: &Pictures) -> ShellState {
    let mut state = glass_plugins(pictures, POKER);
    let rows = rows(&state);
    edit(&mut state, |page| {
        if let Some(chosen) = &mut page.chosen {
            chosen.settings = Some(PluginSettings {
                party: PartyId(1),
                plugin: chosen.id.clone(),
                name: chosen.name.clone(),
                rows,
                waiting: 0,
                rests: false,
                saving: false,
                focus: None,
                choosing: None,
            });
        }
    });
    state
}

/// Changes the settings of the plugin on show, if it has some.
pub fn edit_settings(state: &mut ShellState, change: impl FnOnce(&mut PluginSettings)) {
    edit(state, |page| {
        let chosen = page.chosen.as_mut();
        if let Some(settings) = chosen.and_then(|chosen| chosen.settings.as_mut()) {
            change(settings);
        }
    });
}

/// The same page with each setting changed by `change`.
fn with_each(pictures: &Pictures, change: impl Fn(&mut SettingRow)) -> ShellState {
    let mut state = glass_plugin_settings(pictures);
    edit_settings(&mut state, |settings| {
        settings.rows.iter_mut().for_each(change);
    });
    state
}

fn type_into(row: &mut SettingRow, text: &str) {
    *row = row.clone().with_text(text);
}

/// Two of the settings are changed and not saved.
pub fn glass_plugin_settings_changed(pictures: &Pictures) -> ShellState {
    with_each(pictures, |row| match row.key.as_str() {
        "table" => type_into(row, "The blue table"),
        "watching" => type_into(row, "false"),
        _ => {}
    })
}

/// Some of what stands there would not be taken, and says why.
pub fn glass_plugin_settings_wrong(pictures: &Pictures) -> ShellState {
    with_each(pictures, |row| {
        match row.key.as_str() {
            "table" => type_into(row, &"The longest table ".repeat(4)),
            "chips" => type_into(row, "5"),
            _ => return,
        }
        row.refused = row.change().err().map(|error| SettingRefused {
            fault: error.fault(),
            of: row.text.clone(),
        });
    })
}

/// The plugin cannot start without some of them, and a role is gone.
pub fn glass_plugin_settings_missing(pictures: &Pictures) -> ShellState {
    with_each(pictures, |row| {
        if !matches!(row.key.as_str(), "table" | "pace" | "dealers" | "ranking") {
            return;
        }
        type_into(row, "");
        row.role_gone = row.key == "dealers";
        row.is_set = row.role_gone;
        row.is_missing = true;
        row.saved.clear();
        row.roles.clear();
    })
}
