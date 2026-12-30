//! How a message goes that somebody takes away.

use parties_perm::{Permissions, require};

use super::super::World;
use super::super::access::{Authorized, Reject, Reply};
use crate::audit::{AuditAction, AuditChanges, AuditEntry, AuditTarget};
use crate::storage::MessageHead;

impl World {
    /// `DeleteMessage`: one's own, or with `ManageMessages` anyone's. Only
    /// the second is recorded in the audit log.
    pub(in crate::world) fn delete_message(
        &mut self,
        auth: &Authorized,
        reason: &str,
    ) -> Result<Reply, Reject> {
        let head = Self::named_message(auth)?;
        let own = head.author == Some(auth.user());
        if !own {
            require(auth.held(), Permissions::MANAGE_MESSAGES)?;
        }
        let entry = (!own).then(|| {
            let mut changes = AuditChanges::new();
            changes.set("channel_id", head.channel.0);
            changes.set("author_id", head.author.map_or(0, |author| author.0));
            if let Some(plugin) = self.plugin_of(head.author) {
                changes.set("plugin_id", &plugin.plugin);
            }
            self.audit_by(
                auth,
                AuditAction::MessageDeleted,
                AuditTarget::Message(head.id),
                changes,
                reason,
            )
        });
        self.take_message_away(&head, entry.as_ref())?;
        Ok(Reply::Empty)
    }

    /// Removes a message with all that belongs to it, and tells the sessions
    /// that see its channel.
    pub(in crate::world) fn take_message_away(
        &mut self,
        head: &MessageHead,
        entry: Option<&AuditEntry>,
    ) -> Result<(), Reject> {
        let files = self.read(|storage| storage.attachments_of_message(head.id))?;
        self.persist(|tx| {
            tx.delete_message(head.id)?;
            entry.map_or(Ok(()), |entry| tx.audit(entry))
        })?;
        self.removed_attachments.extend(files);
        if self.last_messages.get(&head.channel) == Some(&head.id) {
            self.refresh_last_message(head.channel);
        }
        self.emit_message_deleted(head.channel, head.id);
        Ok(())
    }
}
