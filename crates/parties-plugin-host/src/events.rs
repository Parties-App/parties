//! The stream of events a plugin reads.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Instant;

use wasmtime::StoreContextMut;
use wasmtime::component::{Destination, StreamProducer, StreamResult};

use crate::run::Shared;
use crate::world::Event;

/// Gives one event at a time, so that the next one is chosen when the plugin
/// asks for it. An event counts as taken when it is handed over.
pub(crate) struct Events {
    pub(crate) shared: Arc<Shared>,
}

impl<D> StreamProducer<D> for Events {
    type Item = Event;
    type Buffer = Option<Event>;

    fn poll_produce<'a>(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        mut store: StoreContextMut<'a, D>,
        mut destination: Destination<'a, Event, Option<Event>>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        let mut inbox = self.shared.inbox();
        if inbox.queues.is_over() {
            return Poll::Ready(Ok(StreamResult::Dropped));
        }
        if !inbox.queues.waits() {
            if finish {
                return Poll::Ready(Ok(StreamResult::Cancelled));
            }
            inbox.reader = Some(context.waker().clone());
            return Poll::Pending;
        }
        // Whoever reads nothing asks whether there is something.
        if destination.remaining(&mut store) == Some(0) {
            return Poll::Ready(Ok(StreamResult::Completed));
        }
        let taken = inbox.queues.take(Instant::now());
        let left_out = inbox.queues.chat_left_out();
        drop(inbox);
        if let Some(count) = left_out {
            let line = format!("{count} chat messages were left out, the plugin was busy");
            self.shared.log.note(&line);
        }
        if let Some((event, credit)) = taken {
            destination.set_buffer(Some(event));
            if let Some(credit) = credit {
                self.shared.world.taken(credit);
            }
        }
        Poll::Ready(Ok(StreamResult::Completed))
    }
}
