//! Single values of the file: on or off, a number, a text.

use std::path::{Path, PathBuf};

use toml::Value;

use super::{ConfigError, Problem, error};

/// A key that is on or off; `default` where the file does not say.
pub(super) fn switch(value: Option<&Value>, key: &str, default: bool) -> Result<bool, ConfigError> {
    value.map_or(Ok(default), |value| {
        value
            .as_bool()
            .ok_or_else(|| error(key, Problem::Type("true or false")))
    })
}

/// A text.
pub(super) fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str, ConfigError> {
    value
        .as_str()
        .ok_or_else(|| error(key, Problem::Type("a string")))
}

/// A path. One that is relative is so to `base`, the directory of the file.
pub(super) fn path(value: &Value, key: &str, base: Option<&Path>) -> Result<PathBuf, ConfigError> {
    let text = string(value, key)?;
    if text.is_empty() {
        return Err(error(key, Problem::Empty));
    }
    let path = PathBuf::from(text);
    Ok(match base {
        Some(base) if path.is_relative() => base.join(path),
        _ => path,
    })
}

/// A whole number in this range.
pub(super) fn int_in<T: TryFrom<i64>>(
    value: &Value,
    key: &str,
    range: (i64, i64),
) -> Result<T, ConfigError> {
    let number = value
        .as_integer()
        .ok_or_else(|| error(key, Problem::Type("an integer")))?;
    if number < range.0 || number > range.1 {
        return Err(error(key, Problem::Range(range.0, range.1)));
    }
    T::try_from(number).map_err(|_| error(key, Problem::Range(range.0, range.1)))
}
