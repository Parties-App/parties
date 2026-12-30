//! The value somebody gives a setting, in writing: a text or a choice as it
//! is, a number in decimal, `true` or `false`, the ids of roles with commas
//! between them. It comes over the network and lies in the database so.

use std::collections::HashSet;

use parties_proto::text::{self, TextError};

use super::setting::{SettingKind, is_a_step};
use crate::limits::MAX_SETTING_ROLES;

/// Why a value is refused. It never quotes the value, which may be a secret.
#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
pub enum ValueError {
    /// It has too many characters.
    #[error("it has more than {most} characters")]
    TooLong {
        /// The most.
        most: u32,
    },
    /// It is no line of plain characters.
    #[error("it has to be one line of plain characters")]
    Text(#[from] TextError),
    /// A secret is empty or has a character that is none.
    #[error("it has to be one line, and not empty")]
    Secret,
    /// It is no number.
    #[error("it is not a number")]
    NotANumber,
    /// The number is too small or too large.
    #[error("it has to be from {least} to {most}")]
    Range {
        /// The least.
        least: f64,
        /// The most.
        most: f64,
    },
    /// The number lies between two steps.
    #[error("it has to be {least} and a number of whole steps of {step}")]
    Step {
        /// Where the steps start.
        least: f64,
        /// The distance between two.
        step: f64,
    },
    /// It is neither on nor off.
    #[error("it has to be true or false")]
    NotAToggle,
    /// It is none of the choices.
    #[error("it is none of the choices")]
    NotAChoice,
    /// It is no list of roles.
    #[error("it has to be the ids of roles with commas between them, each once")]
    NotRoles,
    /// It names too many roles.
    #[error("it names more than {MAX_SETTING_ROLES} roles")]
    TooManyRoles,
}

impl SettingKind {
    /// Reads a value for a setting of this kind, and gives it back as it is
    /// kept: the same value is then the same text.
    ///
    /// # Errors
    ///
    /// A [`ValueError`]: the value is none of this kind, or out of bounds.
    pub fn read(&self, value: &str) -> Result<String, ValueError> {
        match self {
            Self::Text { most, .. } => {
                // Counted as it is kept: a letter may come as two characters
                // and be kept as one, or the other way round.
                let kept = text::topic(value).map_err(|error| match error {
                    TextError::TooLong { .. } => ValueError::TooLong { most: *most },
                    other => ValueError::Text(other),
                })?;
                at_most(&kept, *most)?;
                Ok(kept.into_owned())
            }
            Self::Secret { most } => {
                at_most(value, *most)?;
                if value.is_empty() || value.contains(char::is_control) {
                    return Err(ValueError::Secret);
                }
                Ok(value.to_owned())
            }
            Self::Number {
                least, most, step, ..
            } => number(value, *least, *most, *step),
            Self::Toggle { .. } => match value {
                "true" | "false" => Ok(value.to_owned()),
                _ => Err(ValueError::NotAToggle),
            },
            Self::Choice { choices, .. } => {
                let known = choices.iter().any(|choice| choice.value == value);
                known
                    .then(|| value.to_owned())
                    .ok_or(ValueError::NotAChoice)
            }
            Self::Roles => roles(value),
        }
    }

    /// The value a setting has before anybody gives it one, in writing.
    #[must_use]
    pub fn default_value(&self) -> Option<String> {
        match self {
            Self::Text { default, .. } | Self::Choice { default, .. } => default.clone(),
            Self::Number { default, .. } => default.map(written),
            Self::Toggle { default } => default.map(|on| on.to_string()),
            Self::Secret { .. } | Self::Roles => None,
        }
    }
}

fn at_most(value: &str, most: u32) -> Result<(), ValueError> {
    if value.chars().count() > most as usize {
        Err(ValueError::TooLong { most })
    } else {
        Ok(())
    }
}

fn number(value: &str, least: f64, most: f64, step: Option<f64>) -> Result<String, ValueError> {
    let number: f64 = value.parse().map_err(|_| ValueError::NotANumber)?;
    if number.is_nan() {
        return Err(ValueError::NotANumber);
    }
    if !(least..=most).contains(&number) {
        return Err(ValueError::Range { least, most });
    }
    match step {
        Some(step) if !is_a_step(number, least, step) => Err(ValueError::Step { least, step }),
        _ => Ok(written(number)),
    }
}

/// A number as it is written: zero has no sign.
fn written(number: f64) -> String {
    (number + 0.0).to_string()
}

fn roles(value: &str) -> Result<String, ValueError> {
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for id in value.split(',') {
        let digits = id.bytes().all(|byte| byte.is_ascii_digit());
        let id: u64 = id.parse().map_err(|_| ValueError::NotRoles)?;
        if !digits || id == 0 || !seen.insert(id) {
            return Err(ValueError::NotRoles);
        }
        ids.push(id.to_string());
        if ids.len() > MAX_SETTING_ROLES {
            return Err(ValueError::TooManyRoles);
        }
    }
    Ok(ids.join(","))
}
