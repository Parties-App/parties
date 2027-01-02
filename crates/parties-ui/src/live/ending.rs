//! The end of the core.

use super::LiveCore;
use super::limits::STOP_POLL;

impl LiveCore {
    /// The client is about to end, because somebody wants it to: the engine is
    /// told ([`Engine::will_close`](parties_core::Engine::will_close)). Waits
    /// for nothing, where [`LiveCore::stop`] waits for what is under way.
    pub fn will_stop(&self) {
        if let Some(engine) = self.shared.engine() {
            engine.will_close();
        }
    }

    /// Stops the core: what the sliders hold is saved, the effects that
    /// are under way are waited for, the driver ends, and the engine is
    /// given up, which closes its sessions. Commands sent to the view
    /// model afterwards do nothing.
    pub async fn stop(mut self) {
        // A slider writes its value without a command: the last value is
        // taken now.
        self.shared.last_turn(&self.model);
        loop {
            // Nothing new starts while all places are held; the queues are
            // empty when nothing waits to start either.
            let held = self.places.all().await;
            if self.shared.nothing_owed() {
                let engine = self.shared.stop();
                drop(held);
                // The sessions end and the database is whole in its file
                // before the host goes on, which may be to end.
                if let Some(engine) = engine {
                    engine.close().await;
                }
                break;
            }
            drop(held);
            tokio::time::sleep(STOP_POLL).await;
        }
        for task in core::mem::take(&mut self.tasks) {
            let _ = task.await;
        }
    }
}

/// A core that is dropped without [`LiveCore::stop`] stops at once: what is
/// under way is given up, and the engine with it. The last picture of a
/// stream leaves the window with it.
impl Drop for LiveCore {
    fn drop(&mut self) {
        drop(self.shared.stop());
        for task in &self.tasks {
            task.abort();
        }
        self.model.set_stream_surfaces(Vec::new());
    }
}
