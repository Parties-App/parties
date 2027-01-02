//! The end of an engine.

use core::time::Duration;

use super::Engine;

/// How long [`Engine::close`] waits for the sessions to end before it
/// goes on without them. Each connected session leaves its server first,
/// which takes at most [`LEAVE_TIMEOUT`](crate::limits::LEAVE_TIMEOUT);
/// they leave at the same time.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

impl Engine {
    /// The host is about to end, because somebody wants it to: from here on
    /// no note about a page of a plugin is written, and those there are go
    /// (`docs/architecture/21-plugins.md` section 4.4), whatever keeps the
    /// host from calling [`Engine::close`] in time. Waits for nothing. The
    /// pages that are open stay open.
    pub fn will_close(&self) {
        self.shared.plugin_pages.will_end();
    }

    /// Stops the engine and waits until it has stopped: every session ends,
    /// as when the engine is dropped, audio settings and volumes that just
    /// changed are written, and then the write-ahead log of the client database
    /// is merged into its file.
    ///
    /// Dropping the engine only tells the sessions to end. The database
    /// stays open for as long as anything of the engine is held (a
    /// [`StateReader`], the audio or video controls), and a process that
    /// ends then leaves the last writes in the log beside the file. A
    /// host that is about to end calls this first: afterwards the file
    /// alone is the whole database.
    ///
    /// Sessions that have not ended after [`CLOSE_TIMEOUT`] are not waited
    /// for: what they write later stays in the log, which the next start
    /// reads.
    pub async fn close(&self) {
        crate::audio::keep::write_unsaved(&self.shared).await;
        self.shared.shutdown.send_replace(true);
        self.shared.audio.shutdown();
        let mut state = self.shared.state.subscribe();
        let ended = async {
            let pages = self.shared.plugin_pages.close(&self.shared.runtime);
            let _ = tokio::join!(pages, state.wait_for(|state| state.sessions.is_empty()));
        };
        if tokio::time::timeout(CLOSE_TIMEOUT, ended).await.is_err() {
            tracing::warn!("sessions or pages were still ending when the engine closed");
        }
        // `None`: the runtime is ending, and the log stays for the next
        // start.
        if let Some(Err(error)) = self.shared.with_store(|store, _| store.checkpoint()).await {
            tracing::warn!(%error, "the client database could not be merged");
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shared.shutdown.send_replace(true);
        self.shared.plugin_pages.end();
        // The devices close and the audio worker stops.
        self.shared.audio.shutdown();
    }
}
