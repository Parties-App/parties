//! What `ListPlugins` says of a plugin, for one who asks.

use core::time::Duration;
use std::collections::BTreeSet;

use parties_perm::{ChannelId, Timestamp};
use parties_plugin_api::manifest::{Setting, SettingKind};
use parties_plugin_host::Usage;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{self, PluginSettingKind, PluginState};

use super::{InstalledPlugin, Lacking, PackageState, PluginFacts, RunState, SettingValue};

/// Who asks for the list, and when.
pub(crate) struct Viewer<'a, S> {
    /// Their language, as they wrote it.
    pub language: &'a str,
    /// Whether they see a channel.
    pub sees: S,
    /// The moment.
    pub now: Timestamp,
}

/// How a plugin stands.
struct Standing {
    lacking: Lacking,
    usage: Option<v2::PluginUsage>,
    retry_in_ms: u64,
}

impl From<Lacking> for Standing {
    fn from(lacking: Lacking) -> Self {
        Self {
            lacking,
            usage: None,
            retry_in_ms: 0,
        }
    }
}

impl Standing {
    /// Of a plugin that is to run, by what became of that.
    fn of(run: Option<&RunState>, now: Timestamp) -> Self {
        match run {
            None | Some(RunState::Preparing) => {
                Lacking::new(PluginState::Preparing, "is being prepared").into()
            }
            Some(RunState::Running { gauge, .. }) => Self {
                usage: Some(wire_usage(gauge.read())),
                ..Lacking::new(PluginState::Running, "runs").into()
            },
            Some(RunState::Failed {
                because,
                reason,
                retry_at,
            }) => {
                // 0 is for one that is not started again.
                let left = retry_at.map(|at| at.0.saturating_sub(now.0).max(1));
                Self {
                    retry_in_ms: left.unwrap_or(0),
                    ..Self::from(Lacking {
                        cause: because.cause(),
                        ..Lacking::new(PluginState::Failed, reason)
                    })
                }
            }
        }
    }
}

impl InstalledPlugin {
    /// The plugin as `ListPlugins` has it. `run` is what became of its run, if
    /// it is wanted, and `folder_size` how long its files are, if that is known.
    pub(crate) fn listed(
        &self,
        package: PackageState<'_>,
        run: Option<&RunState>,
        folder_size: Option<u64>,
        viewer: &Viewer<'_, impl Fn(ChannelId) -> bool>,
    ) -> ListedPlugin {
        let standing = self.lacking(package).map(Standing::from);
        let standing = standing.unwrap_or_else(|| Standing::of(run, viewer.now));
        let (seen, unseen): (Vec<_>, Vec<_>) =
            (self.channels.iter().copied()).partition(|channel| (viewer.sees)(*channel));
        let info = v2::PluginInfo {
            id: self.id.to_string(),
            version: self.version.clone(),
            sha512: self.sha512.to_vec().into(),
            enabled: self.enabled,
            state: standing.lacking.state.into(),
            cause: standing.lacking.cause.into(),
            reason: standing.lacking.reason,
            usage: standing.usage,
            retry_in_ms: standing.retry_in_ms,
            is_update: self.was_approved,
            folder_size,
            channel_ids: seen.into_iter().map(|channel| channel.0).collect(),
            works_elsewhere: !unseen.is_empty(),
            ..v2::PluginInfo::default()
        };
        let Some(facts) = package.facts() else {
            return ListedPlugin {
                info,
                settings: Vec::new(),
            };
        };
        let settings = facts.settings.iter();
        ListedPlugin {
            info: facts.described(info, &self.approved, viewer.language),
            settings: settings
                .map(|setting| self.wire_setting(facts, setting, viewer.language))
                .collect(),
        }
    }

    fn wire_setting(
        &self,
        facts: &PluginFacts,
        setting: &Setting,
        language: &str,
    ) -> v2::PluginSetting {
        let given = self.settings.get(&setting.key);
        let value = match given {
            Some(SettingValue::Plain(value)) => value.clone(),
            Some(SettingValue::Secret) => String::new(),
            None => setting.kind.default_value().unwrap_or_default(),
        };
        let hint = setting.hint.as_ref();
        with_bounds(
            v2::PluginSetting {
                key: setting.key.clone(),
                label: facts.say(language, &setting.label),
                hint: hint.map_or_else(String::new, |hint| facts.say(language, hint)),
                required: setting.required,
                is_missing: self.waits_for(setting),
                is_set: given.is_some(),
                value,
                ..v2::PluginSetting::default()
            },
            &setting.kind,
            |label| facts.say(language, label),
        )
    }
}

impl PluginFacts {
    /// What it asks for, with what of it the owner approved.
    pub(super) fn abilities_with(
        &self,
        approved: &BTreeSet<String>,
    ) -> impl Iterator<Item = v2::PluginAbility> {
        self.abilities.iter().map(|ability| v2::PluginAbility {
            approved: approved.contains(&ability.capability),
            ..ability.clone()
        })
    }

    /// `info` with all that is in the package.
    fn described(
        &self,
        info: v2::PluginInfo,
        approved: &BTreeSet<String>,
        language: &str,
    ) -> v2::PluginInfo {
        let notice = self.notice.as_ref();
        let kinds = self.channel_kinds().map(v2::ChannelKind::from);
        v2::PluginInfo {
            name: self.say(language, &self.name),
            summary: self.say(language, &self.summary),
            publisher: self.publisher.clone(),
            notice: notice.map_or_else(String::new, |notice| self.say(language, notice)),
            abilities: self.abilities_with(approved).collect(),
            channel_kinds: kinds.map(i32::from).collect(),
            ..info
        }
    }
}

fn wire_usage(usage: Usage) -> v2::PluginUsage {
    let ms = |time: Duration| u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
    v2::PluginUsage {
        memory: usage.memory,
        memory_limit: usage.memory_limit,
        disk: usage.disk.unwrap_or(0),
        disk_limit: usage.disk_limit,
        processor_ms: ms(usage.processor),
        running_ms: ms(usage.running),
    }
}

/// `setting` with its kind and what a value of it may be.
fn with_bounds(
    setting: v2::PluginSetting,
    kind: &SettingKind,
    say: impl Fn(&str) -> String,
) -> v2::PluginSetting {
    match kind {
        SettingKind::Text { most, .. } => v2::PluginSetting {
            kind: PluginSettingKind::Text.into(),
            most_chars: *most,
            ..setting
        },
        SettingKind::Secret { most } => v2::PluginSetting {
            kind: PluginSettingKind::Secret.into(),
            most_chars: *most,
            ..setting
        },
        SettingKind::Number {
            least, most, step, ..
        } => v2::PluginSetting {
            kind: PluginSettingKind::Number.into(),
            least: *least,
            most: *most,
            step: step.unwrap_or(0.0),
            ..setting
        },
        SettingKind::Toggle { .. } => v2::PluginSetting {
            kind: PluginSettingKind::Toggle.into(),
            ..setting
        },
        SettingKind::Choice { choices, .. } => {
            let choices = choices.iter().map(|choice| v2::PluginChoice {
                value: choice.value.clone(),
                label: say(&choice.label),
            });
            v2::PluginSetting {
                kind: PluginSettingKind::Choice.into(),
                choices: choices.collect(),
                ..setting
            }
        }
        SettingKind::Roles => v2::PluginSetting {
            kind: PluginSettingKind::Roles.into(),
            ..setting
        },
    }
}
