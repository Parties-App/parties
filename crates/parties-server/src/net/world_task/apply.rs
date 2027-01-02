//! What a call of the world caused, carried out.

use super::*;
use crate::outcome::LateAnswer;

impl WorldTask {
    /// Carries out what a call of the world caused.
    pub(super) fn apply(&mut self, outcome: Outcome) {
        let mut overflowed = Vec::new();
        for delivery in outcome.events {
            let frame = v2::ServerFrame {
                kind: Some(Kind::Event(delivery.event)),
            };
            if let Some(bytes) = self.encode(&frame) {
                for recipient in delivery.recipients {
                    self.push(recipient, bytes.clone(), &mut overflowed);
                }
            }
        }
        for LateAnswer {
            session,
            kind,
            response,
        } in outcome.answers
        {
            self.answer(session, Some(kind), response);
        }
        let mut media_changed = false;
        for close in outcome.closes {
            if let Some(outbox) = self.outboxes.remove(&close.session) {
                tracing::info!(
                    session = close.session.0,
                    code = close.code.name(),
                    "session closed by the server"
                );
                outbox.close(close.code);
            }
            media_changed |= self.peers.remove(&close.session).is_some();
        }
        if let Some(routing) = outcome.routing {
            self.routing = routing;
            media_changed = true;
        }
        if let Some(hello) = outcome.hello {
            match server_info(hello, self.shared.plugins.is_some()) {
                Ok(info) => self.shared.set_info(Arc::new(info)),
                Err(error) => tracing::error!(%error, "the new server name does not fit HelloAck"),
            }
        }
        for attachment in outcome.removed_attachments {
            self.shared.cancel_upload(attachment);
            self.shared.files.remove(attachment);
        }
        if let Some((plugins, wanted)) = self.shared.plugins.as_ref().zip(outcome.plugins) {
            plugins.wanted.send_replace(wanted);
        }
        if let Some((plugins, included)) = self.shared.plugins.as_ref().zip(outcome.included) {
            plugins.install_included(included);
        }
        if let Some(error) = outcome.storage_error {
            super::super::Counters::add(&self.shared.counters.storage_errors);
            tracing::error!(%error, "the database failed");
        }
        if media_changed {
            self.publish_media();
        }
        self.end_overflowed(overflowed);
    }
}
