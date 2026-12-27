//! The channel binding of the connection a session is on, shared between the
//! session task and the handles of the session.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use parties_identity::handshake::Exporter;

/// The channel binding of the connection a session is on, for as long as
/// it is on one. A new session is shown as connected before its task runs, so
/// it begins with the binding of its first connection; the task writes that of
/// each connection it serves, before it says that the session is connected,
/// and takes it away when the connection ended.
#[derive(Clone, Default)]
pub(crate) struct ChannelBinding(Arc<Mutex<Option<Exporter>>>);

impl ChannelBinding {
    /// The binding of the connection a new session signed in on.
    pub(crate) fn of(binding: Option<Exporter>) -> Self {
        Self(Arc::new(Mutex::new(binding)))
    }

    /// The session is on a connection with this binding, or on none.
    pub(super) fn set(&self, binding: Option<Exporter>) {
        *self.lock() = binding;
    }

    pub(super) fn get(&self) -> Option<Exporter> {
        *self.lock()
    }

    /// The value is replaced whole: a panic while the lock was held left
    /// it as it was.
    fn lock(&self) -> MutexGuard<'_, Option<Exporter>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
