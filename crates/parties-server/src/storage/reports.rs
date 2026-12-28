//! The table `reports` (`docs/architecture/07-server-management.md`
//! section 12).

use parties_perm::{ChannelId, Timestamp, UserId};
use parties_proto::ids::MessageId;
use parties_proto::v2::{ReportReason, ReportState};
use rusqlite::{Row, params};

use super::chat::{Mentions, id_list};
use super::{Storage, StorageError, Tx, corrupt, loaded, loaded_opt_time, stored, stored_time};
use crate::ids::ReportId;
use crate::reports::{ReportBook, ReportEntry, Subject};

const TABLE: &str = "reports";

/// The message a report is about, as it was when the report was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReportedMessage {
    pub(crate) id: MessageId,
    pub(crate) channel: ChannelId,
    pub(crate) text: String,
    pub(crate) attachment_names: Vec<String>,
    pub(crate) mentions: Mentions,
}

/// How a report was settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Settlement {
    pub(crate) outcome: ReportState,
    pub(crate) by: UserId,
    pub(crate) at: Timestamp,
}

/// A report as the database holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StoredReport {
    pub(crate) id: ReportId,
    pub(crate) reporter: UserId,
    pub(crate) reported: UserId,
    pub(crate) reason: ReportReason,
    pub(crate) note: String,
    pub(crate) message: Option<ReportedMessage>,
    /// `None` while the report is open.
    pub(crate) settled: Option<Settlement>,
    /// The message is in its channel no more. Read, never written.
    pub(crate) message_deleted: bool,
}

fn names_to_json(names: &[String]) -> String {
    serde_json::Value::from(names.to_vec()).to_string()
}

fn message_of(row: &Row<'_>) -> Result<Option<ReportedMessage>, StorageError> {
    let Some(id) = row.get::<_, Option<i64>>(5)? else {
        return Ok(None);
    };
    let names: String = row.get(8)?;
    let mentions: String = row.get(9)?;
    Ok(Some(ReportedMessage {
        id: MessageId(loaded(id)),
        channel: ChannelId(loaded(row.get(6)?)),
        text: row.get(7)?,
        attachment_names: serde_json::from_str(&names)
            .map_err(|_| corrupt(TABLE, "attachments is not a list of names"))?,
        mentions: Mentions::from_json(&mentions)
            .ok_or_else(|| corrupt(TABLE, "mentions is not a list of mentions"))?,
    }))
}

fn settlement_of(row: &Row<'_>) -> Result<Option<Settlement>, StorageError> {
    let Some(outcome) = row.get::<_, Option<i32>>(10)? else {
        return Ok(None);
    };
    Ok(Some(Settlement {
        outcome: ReportState::try_from(outcome)
            .map_err(|_| corrupt(TABLE, "outcome is unknown"))?,
        by: UserId(loaded(row.get(11)?)),
        at: Timestamp(loaded(row.get(12)?)),
    }))
}

impl Storage {
    /// The reports as the world holds them in memory.
    pub(crate) fn report_book(&self) -> Result<ReportBook, StorageError> {
        let mut statement = self
            .connection
            .prepare("SELECT id, reporter_id, user_id, message_id, settled_at FROM reports")?;
        let mut rows = statement.query([])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            let message: Option<i64> = row.get(3)?;
            entries.push((
                ReportId(loaded(row.get(0)?)),
                ReportEntry {
                    reporter: UserId(loaded(row.get(1)?)),
                    subject: Subject {
                        user: UserId(loaded(row.get(2)?)),
                        message: message.map(|id| MessageId(loaded(id))),
                    },
                    settled_at: loaded_opt_time(row.get(4)?),
                },
            ));
        }
        Ok(entries.into_iter().collect())
    }

    /// These reports, newest first.
    pub(crate) fn reports(&self, ids: &[ReportId]) -> Result<Vec<StoredReport>, StorageError> {
        let ids = id_list(ids.iter().map(|id| id.0));
        let sql = format!(
            "SELECT id, reporter_id, user_id, reason, note, message_id, channel_id, text, \
             attachments, mentions, outcome, settled_by, settled_at, \
             NOT EXISTS (SELECT 1 FROM messages WHERE messages.id = reports.message_id) \
             FROM reports WHERE id IN ({ids}) ORDER BY id DESC"
        );
        let mut statement = self.connection.prepare(&sql)?;
        let mut rows = statement.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(StoredReport {
                id: ReportId(loaded(row.get(0)?)),
                reporter: UserId(loaded(row.get(1)?)),
                reported: UserId(loaded(row.get(2)?)),
                reason: ReportReason::try_from(row.get::<_, i32>(3)?)
                    .map_err(|_| corrupt(TABLE, "reason is unknown"))?,
                note: row.get(4)?,
                message: message_of(row)?,
                settled: settlement_of(row)?,
                message_deleted: row.get(13)?,
            });
        }
        Ok(found)
    }
}

impl Tx<'_> {
    /// Writes a new report.
    pub(crate) fn add_report(&self, report: &StoredReport) -> Result<(), StorageError> {
        let message = report.message.as_ref();
        self.tx.execute(
            "INSERT INTO reports (id, reporter_id, user_id, reason, note, message_id, channel_id, \
             text, attachments, mentions) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                stored(report.id.0),
                stored(report.reporter.0),
                stored(report.reported.0),
                report.reason as i32,
                report.note,
                message.map(|message| stored(message.id.0)),
                message.map(|message| stored(message.channel.0)),
                message.map(|message| message.text.as_str()),
                message.map(|message| names_to_json(&message.attachment_names)),
                message.map(|message| message.mentions.to_json()),
            ],
        )?;
        Ok(())
    }

    /// Records how a report was settled.
    pub(crate) fn settle_report(
        &self,
        id: ReportId,
        settlement: Settlement,
    ) -> Result<(), StorageError> {
        self.tx.execute(
            "UPDATE reports SET outcome = ?2, settled_by = ?3, settled_at = ?4 WHERE id = ?1",
            params![
                stored(id.0),
                settlement.outcome as i32,
                stored(settlement.by.0),
                stored_time(settlement.at),
            ],
        )?;
        Ok(())
    }

    /// Removes a report with all it keeps.
    pub(crate) fn delete_report(&self, id: ReportId) -> Result<(), StorageError> {
        self.tx
            .execute("DELETE FROM reports WHERE id = ?1", [stored(id.0)])?;
        Ok(())
    }
}
