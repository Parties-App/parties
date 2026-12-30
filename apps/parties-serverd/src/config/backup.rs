//! `[backup]`: how often the database is copied, and how many copies stay.

use toml::Value;

use super::ConfigError;
use super::values::int_in;

/// The range of `[backup] interval_hours`; 0 is no scheduled backup. The
/// top is a year.
pub const BACKUP_INTERVAL_HOURS_RANGE: (i64, i64) = (0, 8760);

/// The range of `[backup] keep`.
pub const BACKUP_KEEP_RANGE: (i64, i64) = (1, 1000);

/// The default of `[backup] interval_hours`.
pub const DEFAULT_BACKUP_INTERVAL_HOURS: u32 = 24;

/// The default of `[backup] keep`.
pub const DEFAULT_BACKUP_KEEP: u32 = 7;

pub(super) fn interval_hours(value: Option<&Value>) -> Result<u32, ConfigError> {
    value.map_or(Ok(DEFAULT_BACKUP_INTERVAL_HOURS), |value| {
        int_in(value, "backup.interval_hours", BACKUP_INTERVAL_HOURS_RANGE)
    })
}

pub(super) fn keep(value: Option<&Value>) -> Result<u32, ConfigError> {
    value.map_or(Ok(DEFAULT_BACKUP_KEEP), |value| {
        int_in(value, "backup.keep", BACKUP_KEEP_RANGE)
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::{Config, parse};
    use super::*;

    fn read(backup: &str) -> Result<Config, ConfigError> {
        let text = format!("[backup]\n{backup}");
        parse(&text, None, |_| None, None, Some(PathBuf::from("default")))
    }

    /// How often, and how many: what the server takes from its file.
    fn backups(backup: &str) -> (u32, u32) {
        let config = read(backup).expect("a configuration");
        (config.backup_interval_hours, config.backup_keep)
    }

    #[test]
    fn backups_are_read_and_checked() {
        let (hours, keep) = (DEFAULT_BACKUP_INTERVAL_HOURS, DEFAULT_BACKUP_KEEP);
        for (text, expected) in [
            ("", (hours, keep)),
            ("interval_hours = 12", (12, keep)),
            ("keep = 3", (hours, 3)),
            ("interval_hours = 0\nkeep = 5", (0, 5)),
        ] {
            assert_eq!(backups(text), expected, "{text}");
        }
        for (text, key) in [
            ("interval_hours = -1", "backup.interval_hours"),
            ("interval_hours = 8761", "backup.interval_hours"),
            ("keep = 0", "backup.keep"),
            ("keep = 1001", "backup.keep"),
        ] {
            assert_eq!(read(text).expect_err(text).key, key);
        }
    }
}
