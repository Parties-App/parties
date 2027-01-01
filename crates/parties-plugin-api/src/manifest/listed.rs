//! A setting as a server lists it, back to what its values may be.

use parties_proto::v2::{PluginSetting, PluginSettingKind};

use super::setting::{Choice, SettingKind};

impl SettingKind {
    /// The kind of a setting in the list of a server, so that whoever fills it
    /// in reads a value as the server will. The labels of its choices are
    /// texts, and no keys of them. `None` for a kind this version does not
    /// know.
    #[must_use]
    pub fn of_listed(setting: &PluginSetting) -> Option<Self> {
        // Until somebody gives it a value the list has the plugin's own.
        let default = (!setting.is_set && !setting.value.is_empty()).then_some(&setting.value);
        Some(match setting.kind() {
            PluginSettingKind::Unspecified => return None,
            PluginSettingKind::Text => Self::Text {
                most: setting.most_chars,
                default: default.cloned(),
            },
            PluginSettingKind::Secret => Self::Secret {
                most: setting.most_chars,
            },
            PluginSettingKind::Number => Self::Number {
                least: setting.least,
                most: setting.most,
                step: (setting.step > 0.0).then_some(setting.step),
                default: default.and_then(|value| value.parse().ok()),
            },
            PluginSettingKind::Toggle => Self::Toggle {
                default: default.and_then(|value| value.parse().ok()),
            },
            PluginSettingKind::Choice => {
                let choices = setting.choices.iter().map(|choice| Choice {
                    value: choice.value.clone(),
                    label: choice.label.clone(),
                });
                Self::Choice {
                    choices: choices.collect(),
                    default: default.cloned(),
                }
            }
            PluginSettingKind::Roles => Self::Roles,
        })
    }
}
