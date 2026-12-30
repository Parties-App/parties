//! The two directions of a TCP connection as streams of WASI 0.2, in which
//! nothing waits. The socket has a hold on both, because there it is the
//! socket that is shut down.

use std::future::poll_fn;
use std::io;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker, ready};

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use wasmtime_wasi::p2::{InputStream, OutputStream, Pollable, StreamError};

use super::tcp::{Receiving, Sending};
use crate::limits::{NETWORK_STEP, SENT_BEHIND};
use crate::meter::lock;

fn failed(error: io::Error) -> StreamError {
    StreamError::LastOperationFailed(error.into())
}

/// The bytes that come. Nothing is there any more behind the last one.
#[derive(Clone)]
pub(super) struct Input(Arc<Mutex<Option<Receiving>>>);

impl Input {
    pub(super) fn new(receiving: Receiving) -> Self {
        Self(Arc::new(Mutex::new(Some(receiving))))
    }

    pub(super) fn close(&self) {
        *lock(&self.0) = None;
    }
}

#[async_trait]
impl Pollable for Input {
    async fn ready(&mut self) {
        poll_fn(|context| match &mut *lock(&self.0) {
            Some(receiving) => receiving.poll_ready(context),
            None => Poll::Ready(()),
        })
        .await;
    }
}

#[async_trait]
impl InputStream for Input {
    fn read(&mut self, len: usize) -> Result<Bytes, StreamError> {
        let mut input = lock(&self.0);
        let receiving = input.as_mut().ok_or(StreamError::Closed)?;
        if len == 0 {
            return Ok(Bytes::new());
        }
        let mut bytes = BytesMut::zeroed(len.min(NETWORK_STEP));
        let read = receiving.poll_read(&mut Context::from_waker(Waker::noop()), &mut bytes);
        let read = match read {
            Poll::Pending => 0,
            Poll::Ready(Ok(0)) => {
                *input = None;
                return Err(StreamError::Closed);
            }
            Poll::Ready(Ok(read)) => read,
            Poll::Ready(Err(error)) => {
                *input = None;
                return Err(failed(error));
            }
        };
        bytes.truncate(read);
        Ok(bytes.freeze())
    }
}

/// The bytes that go. One piece of them at a time waits here, when the system
/// does not take it at once.
struct Outgoing {
    sending: Option<Sending>,
    waiting: Bytes,
    /// Nothing more is to come behind what waits.
    is_last: bool,
    error: Option<io::Error>,
}

impl Outgoing {
    /// Ready when nothing waits any more.
    fn poll_empty(&mut self, context: &mut Context<'_>) -> Poll<()> {
        while let Some(sending) = &mut self.sending
            && !self.waiting.is_empty()
        {
            match ready!(sending.poll_write(context, &self.waiting)) {
                Ok(written) => drop(self.waiting.split_to(written)),
                Err(error) => {
                    self.error = Some(error);
                    self.sending = None;
                }
            }
        }
        self.waiting = Bytes::new();
        if self.is_last {
            self.sending = None;
        }
        Poll::Ready(())
    }

    fn push(&mut self) -> Poll<()> {
        self.poll_empty(&mut Context::from_waker(Waker::noop()))
    }
}

impl Drop for Outgoing {
    /// The run is over before all was sent. The other side has to see that
    /// something is missing.
    fn drop(&mut self) {
        if !self.waiting.is_empty()
            && let Some(sending) = &mut self.sending
        {
            sending.give_up();
        }
    }
}

/// The stream itself.
pub(super) struct Output(Arc<Mutex<Outgoing>>);

/// What the socket has of it.
pub(super) struct OutputEnd(Arc<Mutex<Outgoing>>);

impl Output {
    pub(super) fn new(sending: Sending) -> (Self, OutputEnd) {
        let outgoing = Arc::new(Mutex::new(Outgoing {
            sending: Some(sending),
            waiting: Bytes::new(),
            is_last: false,
            error: None,
        }));
        (Self(Arc::clone(&outgoing)), OutputEnd(outgoing))
    }
}

impl OutputEnd {
    /// Tells the other side that nothing comes any more, behind what waits.
    pub(super) fn close(&self) {
        let mut outgoing = lock(&self.0);
        outgoing.is_last = true;
        // What waits goes when the plugin waits for it, or drops the stream.
        let _ = outgoing.push();
    }
}

#[async_trait]
impl Pollable for Output {
    async fn ready(&mut self) {
        poll_fn(|context| {
            let mut outgoing = lock(&self.0);
            ready!(outgoing.poll_empty(context));
            match &mut outgoing.sending {
                Some(sending) => sending.poll_ready(context),
                None => Poll::Ready(()),
            }
        })
        .await;
    }
}

#[async_trait]
impl OutputStream for Output {
    fn write(&mut self, bytes: Bytes) -> Result<(), StreamError> {
        let mut outgoing = lock(&self.0);
        if outgoing.sending.is_none() {
            return Err(StreamError::Closed);
        }
        if bytes.len() > NETWORK_STEP || outgoing.push().is_pending() {
            return Err(StreamError::trap("more was written than was asked for"));
        }
        outgoing.waiting = bytes;
        // The rest goes when there is room again.
        let _ = outgoing.push();
        Ok(())
    }

    fn flush(&mut self) -> Result<(), StreamError> {
        self.check_write().map(drop)
    }

    fn check_write(&mut self) -> Result<usize, StreamError> {
        let mut outgoing = lock(&self.0);
        let waits = outgoing.push().is_pending();
        if let Some(error) = outgoing.error.take() {
            return Err(failed(error));
        }
        if outgoing.sending.is_none() || outgoing.is_last {
            return Err(StreamError::Closed);
        }
        Ok(if waits { 0 } else { NETWORK_STEP })
    }
}

impl Drop for Output {
    /// What was taken from the plugin is still sent, for a while.
    fn drop(&mut self) {
        let outgoing = Arc::clone(&self.0);
        {
            let mut outgoing = lock(&outgoing);
            outgoing.is_last = true;
            if outgoing.push().is_ready() {
                return;
            }
        }
        // Without a runtime the run is over.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let sent = poll_fn(|context| lock(&outgoing).poll_empty(context));
                let sent = tokio::time::timeout(SENT_BEHIND, sent).await;
                // Whoever takes nothing for so long gets no more.
                if sent.is_err()
                    && let Some(mut sending) = lock(&outgoing).sending.take()
                {
                    sending.give_up();
                }
            });
        }
    }
}
