//! The end of the client, which somebody wants: the user, an installer, or
//! the system that ends the session.
//!
//! There is one way for all of them: the window closes, and then the client
//! stops ([`Shell::stop`]). Nothing of it is done twice or in another order
//! when the system is in a hurry. What is different then is that it may end
//! the process before all of it is done, so what must not be missing comes
//! first: the engine is told that somebody wants this end
//! ([`LiveCore::will_stop`](parties_ui::live::LiveCore::will_stop)), or the next
//! start takes it for a crash. That waits neither for the window nor for the
//! disk.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use parties_store::Window;

use super::{Inner, Shell, lock};

/// How long the system is kept waiting for the client when it ends the
/// session ([`Shell::quit_within`]). Windows gives every program five seconds
/// (documentation of Microsoft, "Shutdown Changes for Windows Vista"), and
/// shows its user who takes longer. On Unix a second signal after it ends a
/// client that hangs.
pub const SYSTEM_WAITS: Duration = Duration::from_secs(3);

/// How long [`Shell::stop`] waits for work of the shell that still holds
/// the live core (a write of the database) before it stops without it.
const STOP_WAIT: Duration = Duration::from_secs(5);

/// How often it looks.
const STOP_POLL: Duration = Duration::from_millis(5);

/// Whether the client has stopped, for a thread that waits for it.
#[derive(Debug, Default)]
pub(super) struct Stopped {
    is_so: Mutex<bool>,
    told: Condvar,
}

impl Stopped {
    fn tell(&self) {
        *lock(&self.is_so) = true;
        self.told.notify_all();
    }

    /// Waits until it has, but no longer than this. Returns whether it has.
    fn within(&self, patience: Duration) -> bool {
        let waited = self
            .told
            .wait_timeout_while(lock(&self.is_so), patience, |is_so| !*is_so);
        *waited.unwrap_or_else(PoisonError::into_inner).0
    }
}

impl Inner {
    /// Ends the client: the window closes, and `main` stops the rest. From any
    /// thread; waits for nothing. It cannot be taken back, for the engine writes
    /// no note from here on: so it goes past the jobs of the window's thread,
    /// one of which could be dropped, and a window that is not there yet keeps
    /// it in mind ([`WindowControl::quit`](crate::services::WindowControl::quit)).
    /// A start that comes from here on is not taken by a client that goes
    /// ([`Shell::handover`]).
    pub(super) fn quit(&self) {
        self.ending.store(true, Ordering::Release);
        if let Some(core) = self.core() {
            core.will_stop();
        }
        self.window.quit();
    }
}

impl Shell {
    /// Ends the client as "Quit" in the tray does. From any thread; waits for
    /// nothing.
    pub fn quit(&self) {
        self.inner.quit();
    }

    /// [`Shell::quit`], and waits until the client has stopped, but no longer
    /// than `patience`. Returns whether it has. Not on the window's thread,
    /// which has to close the window meanwhile, nor on one of the runtime.
    pub fn quit_within(&self, patience: Duration) -> bool {
        self.quit();
        self.inner.stopped.within(patience)
    }

    /// Stops the client: see the module documentation. A second call does
    /// nothing.
    pub async fn stop(&self) {
        let inner = &self.inner;
        // The place of the window, while the core still takes work.
        let place = inner.place.to_store();
        let core = inner.core();
        if let Some(core) = &core {
            core.will_stop();
        }
        if inner.stopping.swap(true, Ordering::AcqRel) {
            return;
        }
        inner.ui.detach();
        if let Some(updater) = inner.updater.get() {
            updater.stop();
        }
        let hotkeys = lock(&inner.hotkeys).take();
        if let Some(service) = hotkeys {
            // Joins a thread that sleeps a few milliseconds, or waits up to 250 for an X server.
            service.stop();
        }
        let follower = lock(&inner.follower).take();
        if let Some(follower) = follower {
            follower.abort();
            let _ = follower.await;
        }
        let attention = lock(&inner.attention).take();
        if let Some(attention) = attention {
            attention.abort();
            let _ = attention.await;
        }
        if let (Some(core), Some(state)) = (&core, place)
            && state.is_valid()
            && inner.stored_place != Some(state)
        {
            let saved = core
                .with_store(move |store| store.set_window_state(Window::Main, &state))
                .await;
            if let Some(Err(error)) = saved {
                tracing::warn!(%error, "the place of the window could not be saved");
            }
        }
        drop(core);

        // The live core is stopped once nothing of the shell holds it any
        // more: a write of the database that is under way finishes first.
        let held = lock(&inner.core).take();
        if let Some(mut shared) = held {
            let deadline = tokio::time::Instant::now() + STOP_WAIT;
            let core = loop {
                match Arc::try_unwrap(shared) {
                    Ok(core) => break Some(core),
                    Err(still_shared) if tokio::time::Instant::now() < deadline => {
                        shared = still_shared;
                        tokio::time::sleep(STOP_POLL).await;
                    }
                    Err(_) => break None,
                }
            };
            match core {
                Some(core) => core.stop().await,
                // Dropped by its last holder, which stops it at once.
                None => tracing::warn!("the client stopped while work of the shell was under way"),
            }
        }
        inner.cues.stop();
        tracing::info!("the client stopped");
        inner.stopped.tell();
    }
}
