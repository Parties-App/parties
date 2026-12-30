//! The keys that are on or off.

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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::{Config, parse};
    use super::*;

    fn read(text: &str) -> Result<Config, ConfigError> {
        parse(text, None, |_| None, None, Some(PathBuf::from("default")))
    }

    #[test]
    fn plugins_are_on_unless_the_operator_says_otherwise() {
        assert!(read("").expect("valid").plugins);
        assert!(read("[plugins]").expect("valid").plugins);
        let off = read("[plugins]\nenabled = false").expect("valid");
        assert!(!off.plugins);
        for (text, key) in [
            ("[plugins]\nenabled = 0", "plugins.enabled"),
            ("[plugins]\nmemory = 1", "plugins.memory"),
        ] {
            assert_eq!(read(text).expect_err(text).key, key, "{text}");
        }
    }
}
