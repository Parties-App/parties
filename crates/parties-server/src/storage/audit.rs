//! The table `audit_log` (`docs/architecture/07-server-management.md`
//! section 6).

use parties_perm::{Timestamp, UserId};
use parties_proto::ids::AuditEntryId;
use parties_proto::v2::AuditTargetKind;
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter};

use super::chat::{first_id_at, id_list};
use super::{Storage, StorageError, Tx, corrupt, loaded, stored};
use crate::audit::{AuditAction, AuditEntry, AuditTarget, changes_from_json, changes_to_json};
use crate::ids::ReportId;

/// What `FetchAuditLog` asks for
/// (`docs/architecture/07-server-management.md` section 6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditQuery {
    /// Only entries older than this one. The page is then newest first.
    pub before: Option<AuditEntryId>,
    /// Only entries newer than this one. The page is then oldest first.
    pub after: Option<AuditEntryId>,
    /// Only entries of this actor.
    pub actor: Option<UserId>,
    /// Only entries of this action.
    pub action: Option<AuditAction>,
    /// Only entries about targets of this kind, as its wire number.
    pub target_kind: Option<i32>,
    /// Only entries about the target with this id, of the kind above.
    pub target_id: Option<u64>,
    /// Only entries written at or after this instant.
    pub since: Option<Timestamp>,
    /// Only entries written before this instant.
    pub until: Option<Timestamp>,
    /// Entries about these reports are left out.
    pub hidden_reports: Vec<ReportId>,
    /// How many entries at most.
    pub limit: usize,
}

impl Storage {
    /// The newest entries of the audit log, newest first, at most `limit`.
    ///
    /// # Errors
    ///
    /// [`StorageError::Corrupt`] when an entry cannot be read.
    pub fn audit_log(&self, limit: usize) -> Result<Vec<AuditEntry>, StorageError> {
        Ok(self
            .audit_page(&AuditQuery {
                limit,
                ..AuditQuery::default()
            })?
            .0)
    }

    /// A page of the audit log: the entries that match, newest first, or
    /// oldest first after `query.after`; and whether there is no further
    /// entry in that direction.
    ///
    /// # Errors
    ///
    /// [`StorageError::Corrupt`] when an entry cannot be read.
    pub fn audit_page(&self, query: &AuditQuery) -> Result<(Vec<AuditEntry>, bool), StorageError> {
        const TABLE: &str = "audit_log";
        let mut conditions: Vec<String> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        let mut condition = |text: &str, value: Value| {
            values.push(value);
            conditions.push(text.replace('?', &format!("?{}", values.len())));
        };
        if let Some(before) = query.before {
            condition("id < ?", Value::Integer(stored(before.0)));
        }
        if let Some(after) = query.after {
            condition("id > ?", Value::Integer(stored(after.0)));
        }
        if let Some(actor) = query.actor {
            condition("actor_id = ?", Value::Integer(stored(actor.0)));
        }
        if let Some(action) = query.action {
            condition("action = ?", Value::Integer((action as i32).into()));
        }
        if let Some(kind) = query.target_kind {
            condition("target_kind = ?", Value::Integer(kind.into()));
        }
        if let Some(id) = query.target_id {
            condition("target_id = ?", Value::Integer(stored(id)));
        }
        // An identifier carries the instant it was assigned at.
        if let Some(since) = query.since {
            condition("id >= ?", Value::Integer(stored(first_id_at(since))));
        }
        if let Some(until) = query.until {
            condition("id < ?", Value::Integer(stored(first_id_at(until))));
        }
        if !query.hidden_reports.is_empty() {
            let kind = AuditTargetKind::Report as i32;
            let ids = id_list(query.hidden_reports.iter().map(|id| id.0));
            conditions.push(format!(
                "NOT (target_kind = {kind} AND target_id IN ({ids}))"
            ));
        }
        let filter = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };
        let order = if query.after.is_some() { "ASC" } else { "DESC" };
        // One more than asked for says whether there is more.
        let limit = i64::try_from(query.limit.saturating_add(1)).unwrap_or(i64::MAX);
        let sql = format!(
            "SELECT id, actor_id, action, target_kind, target_id, target_name, changes, reason \
             FROM audit_log {filter} ORDER BY id {order} LIMIT {limit}"
        );
        let mut statement = self.connection.prepare(&sql)?;
        let mut rows = statement.query(params_from_iter(values))?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            let actor: Option<i64> = row.get(1)?;
            let action: i32 = row.get(2)?;
            let kind: i32 = row.get(3)?;
            let changes: String = row.get(6)?;
            entries.push(AuditEntry {
                id: AuditEntryId(loaded(row.get(0)?)),
                actor: actor.map(|actor| UserId(loaded(actor))),
                action: AuditAction::try_from(action)
                    .ok()
                    .filter(|action| *action != AuditAction::Unspecified)
                    .ok_or_else(|| corrupt(TABLE, "action is unknown"))?,
                target: AuditTarget::from_wire(kind, loaded(row.get(4)?))
                    .ok_or_else(|| corrupt(TABLE, "target_kind is unknown"))?,
                target_name: row.get(5)?,
                changes: changes_from_json(&changes)
                    .ok_or_else(|| corrupt(TABLE, "changes is not a list of changes"))?,
                reason: row.get(7)?,
            });
        }
        let reached_end = entries.len() <= query.limit;
        entries.truncate(query.limit);
        Ok((entries, reached_end))
    }

    /// How many entries the audit log has.
    ///
    /// # Errors
    ///
    /// [`StorageError::Sqlite`] when SQLite fails.
    pub fn audit_len(&self) -> Result<u64, StorageError> {
        let count: i64 =
            self.connection
                .query_row("SELECT COUNT(*) FROM audit_log", [], |row| row.get(0))?;
        Ok(loaded(count))
    }
}

impl Tx<'_> {
    /// Appends an entry to the audit log.
    pub(crate) fn audit(&self, entry: &AuditEntry) -> Result<(), StorageError> {
        let (kind, target) = entry.target.to_wire();
        self.tx
            .prepare_cached(
                "INSERT INTO audit_log (id, actor_id, action, target_kind, target_id, \
                 target_name, changes, reason) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?
            .execute(params![
                stored(entry.id.0),
                entry.actor.map(|actor| stored(actor.0)),
                entry.action as i32,
                kind as i32,
                stored(target),
                entry.target_name,
                changes_to_json(&entry.changes),
                entry.reason,
            ])?;
        Ok(())
    }

    /// Removes the audit entries older than `before`, at most `limit`, the
    /// oldest first: the retention setting, the only thing that ever
    /// removes one. Says how many went.
    pub(crate) fn delete_audit_before(
        &self,
        before: u64,
        limit: usize,
    ) -> Result<usize, StorageError> {
        let sql = format!(
            "DELETE FROM audit_log WHERE id IN \
             (SELECT id FROM audit_log WHERE id < ?1 ORDER BY id LIMIT {limit})"
        );
        Ok(self.tx.execute(&sql, [stored(before)])?)
    }
}
