//! How the file of the database is written.

use rusqlite::Connection;

use super::StorageError;

/// Sets a connection up that writes to a file.
pub(super) fn configure(connection: &Connection) -> Result<(), StorageError> {
    // Readers do not block the writer, and a commit costs one write to the
    // log.
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    // What is deleted is overwritten, so that a secret of a plugin that is
    // gone is as a rule in no backup made after that. A copy that SQLite left
    // when it moved rows between pages is not reached.
    connection.pragma_update(None, "secure_delete", true)?;
    Ok(())
}
