//! `[[setting]]`: what the owner of a party tells a plugin.

use std::collections::HashSet;

use parties_proto::text;
use toml::Value;

use super::section::{Fault, ManifestError, Section};
use super::{flag, string, text_key, whole, word};
use crate::limits::{CHOICES, MAX_SETTING_CHARS, MAX_SETTING_KEY_LEN};
use crate::line;

/// One setting. The client makes the page for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    /// The name the plugin asks for it by.
    pub key: String,
    /// The key of its text.
    pub label: String,
    /// The key of a line that says more about it.
    pub hint: Option<String>,
    /// The plugin stays off until it has a value.
    pub required: bool,
    /// What it holds.
    pub kind: SettingKind,
}

/// What a setting holds, and what it has before the owner touches it.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingKind {
    /// `text`
    Text {
        /// The most characters.
        most: u32,
        /// The value without the owner's.
        default: Option<String>,
    },
    /// `secret`: a text that is written and never shown again.
    Secret {
        /// The most characters.
        most: u32,
    },
    /// `number`
    Number {
        /// The least.
        least: f64,
        /// The most.
        most: f64,
        /// The distance between two values; none for any value between.
        step: Option<f64>,
        /// The value without the owner's.
        default: Option<f64>,
    },
    /// `toggle`
    Toggle {
        /// The value without the owner's.
        default: Option<bool>,
    },
    /// `choice`: one of these.
    Choice {
        /// What there is to choose from.
        choices: Vec<Choice>,
        /// The [`Choice::value`] without the owner's.
        default: Option<String>,
    },
    /// `roles`: roles of the party.
    Roles,
}

/// One thing to choose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// What the plugin is told.
    pub value: String,
    /// The key of its text.
    pub label: String,
}

impl Setting {
    pub(super) fn text_keys(&self) -> impl Iterator<Item = &str> {
        let choices = match &self.kind {
            SettingKind::Choice { choices, .. } => choices.as_slice(),
            _ => &[],
        };
        let choices = choices.iter().map(|choice| choice.label.as_str());
        core::iter::once(self.label.as_str())
            .chain(self.hint.as_deref())
            .chain(choices)
    }
}

pub(super) fn read(sections: Vec<Section>) -> Result<Vec<Setting>, ManifestError> {
    let mut keys = HashSet::new();
    let mut settings = Vec::with_capacity(sections.len());
    for mut section in sections {
        let setting = Setting {
            key: section.need("key", |value| unlike(&mut keys, value))?,
            label: section.need("label", text_key)?,
            hint: section.get("hint", text_key)?,
            required: section.get("required", flag)?.unwrap_or_default(),
            kind: kind(&mut section)?,
        };
        section.finish()?;
        settings.push(setting);
    }
    Ok(settings)
}

/// A word that is not among the ones before it.
fn unlike(before: &mut HashSet<String>, value: &Value) -> Result<String, Fault> {
    let word = word(value, MAX_SETTING_KEY_LEN)?;
    if before.insert(word.clone()) {
        Ok(word)
    } else {
        Err(Fault::Repeated)
    }
}

/// The kind and the keys that belong to it. Those of another kind stay in
/// `section` and are unknown there.
fn kind(section: &mut Section) -> Result<SettingKind, ManifestError> {
    let kind = section.need("kind", |value| string(value).map(str::to_owned))?;
    match kind.as_str() {
        "text" => {
            let most = most_chars(section)?;
            let default = section.get("default", |value| short(value, most))?;
            Ok(SettingKind::Text { most, default })
        }
        "secret" => Ok(SettingKind::Secret {
            most: most_chars(section)?,
        }),
        "number" => number_kind(section),
        "toggle" => Ok(SettingKind::Toggle {
            default: section.get("default", flag)?,
        }),
        "choice" => choice_kind(section),
        "roles" => Ok(SettingKind::Roles),
        _ => Err(section.fault(
            "kind",
            Fault::Rule("has to be text, secret, number, toggle, choice or roles"),
        )),
    }
}

fn most_chars(section: &mut Section) -> Result<u32, ManifestError> {
    let most = section.get("most", |value| whole(value, MAX_SETTING_CHARS))?;
    Ok(most.unwrap_or(MAX_SETTING_CHARS))
}

/// The text a setting has before the owner writes one: a line, or nothing.
fn short(value: &Value, most: u32) -> Result<String, Fault> {
    let given = string(value)?;
    let most = most as usize;
    if given.chars().count() > most {
        return Err(Fault::TooLong { most });
    }
    line::check(given, text::topic)?;
    Ok(given.to_owned())
}

fn number(value: &Value) -> Result<f64, Fault> {
    let number = match value {
        Value::Integer(whole) => *whole as f64,
        Value::Float(number) => *number,
        _ => return Err(Fault::Kind("a number")),
    };
    if number.is_finite() {
        Ok(number)
    } else {
        Err(Fault::Kind("a number"))
    }
}

fn number_kind(section: &mut Section) -> Result<SettingKind, ManifestError> {
    let least = section.need("least", number)?;
    let most = section.need("most", |value| match number(value)? {
        most if most > least => Ok(most),
        _ => Err(Fault::Rule("has to be more than least")),
    })?;
    let step = section.get("step", |value| match number(value)? {
        step if step > 0.0 && step <= most - least => Ok(step),
        _ => Err(Fault::Rule(
            "has to be more than 0 and fit between least and most",
        )),
    })?;
    let default = section.get("default", |value| match number(value)? {
        default if !(least..=most).contains(&default) => {
            Err(Fault::Rule("has to be from least to most"))
        }
        default if step.is_some_and(|step| !is_a_step(default, least, step)) => {
            Err(Fault::Rule("has to be least and a number of whole steps"))
        }
        default => Ok(default),
    })?;
    Ok(SettingKind::Number {
        least,
        most,
        step,
        default,
    })
}

/// Whether `number` is `least` and a number of whole steps, but for what is
/// lost when a fraction such as 0.1 is written in binary: that is a part of
/// the numbers themselves, whatever the size of a step.
pub(super) fn is_a_step(number: f64, least: f64, step: f64) -> bool {
    let nearest = least + ((number - least) / step).round() * step;
    let lost = 8.0 * f64::EPSILON * number.abs().max(least.abs());
    (number - nearest).abs() <= lost
}

fn choice_kind(section: &mut Section) -> Result<SettingKind, ManifestError> {
    let tables = section.tables("choices", *CHOICES.end())?;
    if tables.len() < *CHOICES.start() {
        return Err(section.fault(
            "choices",
            Fault::TooFew {
                least: *CHOICES.start(),
            },
        ));
    }
    let mut values = HashSet::new();
    let mut choices = Vec::with_capacity(tables.len());
    for mut choice in tables {
        choices.push(Choice {
            value: choice.need("value", |value| unlike(&mut values, value))?,
            label: choice.need("label", text_key)?,
        });
        choice.finish()?;
    }
    let default = section.get("default", |value| match string(value)? {
        default if values.contains(default) => Ok(default.to_owned()),
        _ => Err(Fault::Rule("has to be the value of one of the choices")),
    })?;
    Ok(SettingKind::Choice { choices, default })
}
