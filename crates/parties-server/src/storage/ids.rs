//! Which identifiers are given already.

use super::{Storage, StorageError, loaded};

impl Storage {
    /// The largest identifier the database holds, 0 when it holds none. The
    /// world resumes assigning identifiers after it.
    ///
    /// # Errors
    ///
    /// [`StorageError::Sqlite`] when SQLite fails.
    pub fn max_assigned_id(&self) -> Result<u64, StorageError> {
        let mut largest = 0u64;
        for table in [
            "users",
            "former_members",
            "roles",
            "channels",
            "join_codes",
            "bans",
            "audit_log",
            "messages",
            "attachments",
            "reports",
            "plugins",
            "plugin_authors",
            "plugin_activities",
        ] {
            let value: Option<i64> =
                self.connection
                    .query_row(&format!("SELECT MAX(id) FROM {table}"), [], |row| {
                        row.get(0)
                    })?;
            largest = largest.max(value.map_or(0, loaded));
        }
        Ok(largest)
    }
}
