//! Giving the thread back between two steps of a stream.

use std::task::{Context, Poll};

/// Stands between two steps of a stream the host writes.
///
/// A plugin may hand a stream the host reads to one the host writes. wasmtime
/// then copies in a loop of its own, in which no code of the plugin runs that
/// the clock could interrupt. So a step is never followed by another before
/// everybody else on the thread had their turn: above all whoever ends the
/// plugin, and the share of the processor.
#[derive(Debug, Default)]
pub(crate) struct Pause {
    is_due: bool,
}

impl Pause {
    /// A step was made.
    pub(crate) fn after_step(&mut self) {
        self.is_due = true;
    }

    /// Ready when the next step may be made. Otherwise it is asked again at
    /// once.
    pub(crate) fn poll(&mut self, context: &Context<'_>) -> Poll<()> {
        if std::mem::take(&mut self.is_due) {
            context.waker().wake_by_ref();
            return Poll::Pending;
        }
        Poll::Ready(())
    }
}
