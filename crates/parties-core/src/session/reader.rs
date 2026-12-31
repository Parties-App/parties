//! What a session gives out: its state, and what changed in it.

use std::sync::Arc;

use tokio::sync::{broadcast, watch};

use crate::chat::ChatDiagnostics;
use crate::diagnostics::SessionDiagnostics;
use crate::state::{ChangeBatch, SessionState, VoiceDiagnostics};
use crate::video::VideoDiagnostics;

/// Reads the state of one session.
///
/// To follow a collection row by row: take a [`ChangeStream`] first, then
/// the snapshot, and apply every batch whose
/// [`revision`](ChangeBatch::revision) is greater than the snapshot's.
pub struct SessionReader {
    snapshot: watch::Receiver<Arc<SessionState>>,
    /// Never read: new subscribers are made from it.
    changes: broadcast::Receiver<ChangeBatch>,
    diagnostics: watch::Receiver<VoiceDiagnostics>,
    chat_diagnostics: watch::Receiver<ChatDiagnostics>,
    video_diagnostics: watch::Receiver<Arc<VideoDiagnostics>>,
    session_diagnostics: watch::Receiver<Arc<SessionDiagnostics>>,
}

impl Clone for SessionReader {
    fn clone(&self) -> Self {
        Self {
            snapshot: self.snapshot.clone(),
            changes: self.changes.resubscribe(),
            diagnostics: self.diagnostics.clone(),
            chat_diagnostics: self.chat_diagnostics.clone(),
            video_diagnostics: self.video_diagnostics.clone(),
            session_diagnostics: self.session_diagnostics.clone(),
        }
    }
}

impl core::fmt::Debug for SessionReader {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SessionReader").finish_non_exhaustive()
    }
}

impl SessionReader {
    pub(crate) const fn new(
        snapshot: watch::Receiver<Arc<SessionState>>,
        changes: broadcast::Receiver<ChangeBatch>,
        diagnostics: watch::Receiver<VoiceDiagnostics>,
        chat_diagnostics: watch::Receiver<ChatDiagnostics>,
        video_diagnostics: watch::Receiver<Arc<VideoDiagnostics>>,
        session_diagnostics: watch::Receiver<Arc<SessionDiagnostics>>,
    ) -> Self {
        Self {
            snapshot,
            changes,
            diagnostics,
            chat_diagnostics,
            video_diagnostics,
            session_diagnostics,
        }
    }

    /// The connection of the session and the counts of the audio tracks
    /// it receives, as last sampled. They are sampled only while a
    /// diagnostics view is on show
    /// ([`DiagnosticsControl::set_on_show`](crate::DiagnosticsControl::set_on_show)),
    /// at most every
    /// [`DIAGNOSTICS_INTERVAL`](crate::limits::DIAGNOSTICS_INTERVAL); what
    /// is read otherwise is from the last time one was, or empty. Like the
    /// other diagnostics they are not part of the snapshot.
    #[must_use]
    pub fn session_diagnostics(&self) -> Arc<SessionDiagnostics> {
        Arc::clone(&self.session_diagnostics.borrow())
    }

    /// Waits for a sample of [`Self::session_diagnostics`] newer than the
    /// last one this reader returned from here. `None` once the session
    /// has ended.
    pub async fn session_diagnostics_changed(&mut self) -> Option<Arc<SessionDiagnostics>> {
        self.session_diagnostics.changed().await.ok()?;
        Some(Arc::clone(&self.session_diagnostics.borrow_and_update()))
    }

    /// The diagnostics of the session's video, as last sampled: the
    /// statistics of each share and of each stream the user watches, and
    /// what became of the session's frames. They are not part of the
    /// snapshot, and a change of them is not a change of the state.
    #[must_use]
    pub fn video_diagnostics(&self) -> Arc<VideoDiagnostics> {
        Arc::clone(&self.video_diagnostics.borrow())
    }

    /// Waits for video diagnostics newer than the last ones this reader
    /// returned from here. They change at most every
    /// [`VIDEO_DIAGNOSTICS_INTERVAL`](crate::limits::VIDEO_DIAGNOSTICS_INTERVAL),
    /// and only while the session shares or watches something. `None`
    /// once the session has ended.
    pub async fn video_diagnostics_changed(&mut self) -> Option<Arc<VideoDiagnostics>> {
        self.video_diagnostics.changed().await.ok()?;
        Some(Arc::clone(&self.video_diagnostics.borrow_and_update()))
    }

    /// What the server sent about the chat, files and pictures that the
    /// session did not keep, counted since the session began. Like the
    /// voice diagnostics they are not part of the snapshot.
    #[must_use]
    pub fn chat_diagnostics(&self) -> ChatDiagnostics {
        *self.chat_diagnostics.borrow()
    }

    /// The diagnostics of the session's voice, as last sampled: the
    /// round-trip time and what became of the voice datagrams. They are
    /// not part of the snapshot, and a change of them is not a change of
    /// the state: a view that shows them asks here.
    #[must_use]
    pub fn voice_diagnostics(&self) -> VoiceDiagnostics {
        *self.diagnostics.borrow()
    }

    /// Waits for diagnostics newer than the last ones this reader
    /// returned from here. They change at most every
    /// [`DIAGNOSTICS_INTERVAL`](crate::limits::DIAGNOSTICS_INTERVAL), and
    /// only while the session is in a voice room. `None` once the session
    /// has ended.
    pub async fn voice_diagnostics_changed(&mut self) -> Option<VoiceDiagnostics> {
        self.diagnostics.changed().await.ok()?;
        Some(*self.diagnostics.borrow_and_update())
    }

    /// The state right now. After the session ended it is the last state
    /// it had.
    #[must_use]
    pub fn snapshot(&self) -> Arc<SessionState> {
        Arc::clone(&self.snapshot.borrow())
    }

    /// Waits for a state newer than the last one this reader returned from
    /// here. `None` once the session has ended.
    pub async fn changed(&mut self) -> Option<Arc<SessionState>> {
        self.snapshot.changed().await.ok()?;
        Some(Arc::clone(&self.snapshot.borrow_and_update()))
    }

    /// Waits until the state satisfies `wanted` and returns it. `None`
    /// when the session ended first.
    pub async fn wait_for(
        &mut self,
        mut wanted: impl FnMut(&SessionState) -> bool,
    ) -> Option<Arc<SessionState>> {
        let state = self.snapshot.wait_for(|state| wanted(state)).await.ok()?;
        Some(Arc::clone(&state))
    }

    /// The changes from now on.
    #[must_use]
    pub fn changes(&self) -> ChangeStream {
        ChangeStream {
            receiver: self.changes.resubscribe(),
        }
    }
}

/// What a [`ChangeStream`] yields.
#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    /// The changes of one input.
    Batch(ChangeBatch),
    /// The subscriber fell more than
    /// [`CHANGE_STREAM_CAPACITY`](crate::limits::CHANGE_STREAM_CAPACITY)
    /// batches behind and the oldest ones are gone. Read the snapshot
    /// again; the stream goes on from the oldest batch still held.
    Resync,
}

/// The changes of one session's state, in order.
#[derive(Debug)]
pub struct ChangeStream {
    receiver: broadcast::Receiver<ChangeBatch>,
}

impl ChangeStream {
    /// Waits for the next batch. `None` once the session has ended and
    /// everything it published was read. Cancel-safe.
    pub async fn next(&mut self) -> Option<Update> {
        match self.receiver.recv().await {
            Ok(batch) => Some(Update::Batch(batch)),
            Err(broadcast::error::RecvError::Lagged(_)) => Some(Update::Resync),
            Err(broadcast::error::RecvError::Closed) => None,
        }
    }
}
