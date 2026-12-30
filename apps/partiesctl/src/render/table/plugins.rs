//! Plugins and their settings.

use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{PluginSetting, PluginSettingKind};

use super::{NONE, columns, fields, named, text_or_none, yes_no};
use crate::output::Names;
use crate::render::json::plugins::{setting_kind_name, state_name};
use crate::text::visible;

const HEADERS: [&str; 5] = ["ID", "NAME", "VERSION", "ON", "STATE"];

/// Every plugin on a line.
pub(super) fn list(names: &Names, plugins: &[ListedPlugin]) -> String {
    let rows: Vec<Vec<String>> = plugins
        .iter()
        .map(|plugin| {
            let info = &plugin.info;
            vec![
                visible(&info.id).into_owned(),
                text_or_none(&info.name),
                text_or_none(&info.version),
                yes_no(info.enabled),
                state_name(info.state()).to_owned(),
            ]
        })
        .collect();
    let mut text = columns(&HEADERS, &rows);
    for plugin in plugins {
        text.push('\n');
        text.push_str(&one(names, plugin));
    }
    text
}

/// Everything about one plugin.
pub(super) fn one(names: &Names, plugin: &ListedPlugin) -> String {
    let info = &plugin.info;
    let joined = |texts: &[String]| text_or_none(&texts.join(", "));
    let channels: Vec<String> = info
        .channel_ids
        .iter()
        .map(|channel| named(&names.channels, *channel))
        .collect();
    let mut text = fields(&[
        ("id", visible(&info.id).into_owned()),
        ("name", text_or_none(&info.name)),
        ("summary", text_or_none(&info.summary)),
        ("publisher", text_or_none(&info.publisher)),
        ("version", text_or_none(&info.version)),
        ("on", yes_no(info.enabled)),
        ("state", state_name(info.state()).to_owned()),
        ("reason", text_or_none(&info.reason)),
        ("asks for", joined(&info.capabilities)),
        ("not approved", joined(&info.unapproved)),
        // Each name is made safe to print already.
        (
            "channels",
            if channels.is_empty() {
                NONE.to_owned()
            } else {
                channels.join(", ")
            },
        ),
    ]);
    if !plugin.settings.is_empty() {
        let rows: Vec<Vec<String>> = plugin.settings.iter().map(setting_row).collect();
        text.push_str(&columns(
            &["SETTING", "KIND", "REQUIRED", "VALUE", "WHAT"],
            &rows,
        ));
    }
    text
}

fn setting_row(setting: &PluginSetting) -> Vec<String> {
    let value = if setting.kind() != PluginSettingKind::Secret {
        text_or_none(&setting.value)
    } else if setting.is_set {
        "(a secret)".to_owned()
    } else {
        NONE.to_owned()
    };
    let mut kind = setting_kind_name(setting.kind()).to_owned();
    if !setting.choices.is_empty() {
        kind = format!("{kind}: {}", visible(&setting.choices.join(", ")));
    }
    vec![
        visible(&setting.key).into_owned(),
        kind,
        yes_no(setting.required),
        value,
        text_or_none(&setting.label),
    ]
}
