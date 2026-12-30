//! Reading and writing files as streams. Every step is one call of the
//! system, on the thread of the plugin and in its time. Nothing is kept
//! between two steps, so that an open stream costs the host nothing.

use std::fs::File;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use tokio::sync::oneshot;
use wasmtime::StoreContextMut;
use wasmtime::component::{Source, StreamConsumer, StreamResult};
use wasmtime_wasi::p2::{InputStream, OutputStream, Pollable, StreamError};
use wasmtime_wasi::p3::bindings::filesystem::types::ErrorCode;

use super::Folder;
use super::changes::{Place, read_at};
use super::errors::{code, newer_code};
use crate::limits::FILE_STEP;
use crate::pause::Pause;

/// A file that is read, in WASI 0.2.
pub(super) struct Reader {
    pub(super) file: Arc<File>,
    pub(super) offset: u64,
}

#[async_trait]
impl Pollable for Reader {
    async fn ready(&mut self) {}
}

#[async_trait]
impl InputStream for Reader {
    fn read(&mut self, len: usize) -> Result<Bytes, StreamError> {
        if len == 0 {
            return Ok(Bytes::new());
        }
        let mut bytes = BytesMut::zeroed(len.min(FILE_STEP));
        let read = match read_at(&self.file, &mut bytes, self.offset) {
            Ok(0) => return Err(StreamError::Closed),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => 0,
            Err(error) => return Err(StreamError::LastOperationFailed(error.into())),
        };
        self.offset += read as u64;
        bytes.truncate(read);
        Ok(bytes.freeze())
    }
}

/// Bytes that go to a file, in either version.
pub(super) struct Writer {
    pub(super) folder: Folder,
    pub(super) file: Arc<File>,
    pub(super) place: Place,
}

impl Writer {
    fn step(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let bytes = &bytes[..bytes.len().min(FILE_STEP)];
        let written = self.folder.write(&self.file, bytes, self.place)?;
        if written == 0 && !bytes.is_empty() {
            return Err(io::ErrorKind::WriteZero.into());
        }
        if let Place::At(offset) = &mut self.place {
            *offset += written as u64;
        }
        Ok(written)
    }
}

/// A file that is written, in WASI 0.2.
pub(super) struct Output {
    writer: Option<Writer>,
}

impl Output {
    pub(super) fn new(writer: Writer) -> Self {
        Self {
            writer: Some(writer),
        }
    }
}

#[async_trait]
impl Pollable for Output {
    async fn ready(&mut self) {}
}

#[async_trait]
impl OutputStream for Output {
    fn write(&mut self, mut bytes: Bytes) -> Result<(), StreamError> {
        while !bytes.is_empty() {
            let writer = self.writer.as_mut().ok_or(StreamError::Closed)?;
            match writer.step(&bytes) {
                Ok(written) => drop(bytes.split_to(written)),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => {
                    self.writer = None;
                    return Err(StreamError::LastOperationFailed(error.into()));
                }
            }
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), StreamError> {
        self.check_write().map(|_| ())
    }

    fn check_write(&mut self) -> Result<usize, StreamError> {
        self.writer.as_ref().ok_or(StreamError::Closed)?;
        Ok(FILE_STEP)
    }
}

/// A file that is written, in WASI 0.3.
pub(super) struct Consumer {
    writer: Writer,
    pause: Pause,
    /// Whoever waits for the end of it.
    result: Option<oneshot::Sender<Result<(), ErrorCode>>>,
}

impl Consumer {
    pub(super) fn new(writer: Writer, result: oneshot::Sender<Result<(), ErrorCode>>) -> Self {
        Self {
            writer,
            pause: Pause::default(),
            result: Some(result),
        }
    }

    fn end(&mut self, result: Result<(), ErrorCode>) {
        if let Some(waiting) = self.result.take() {
            // The plugin may have dropped the other side.
            let _ = waiting.send(result);
        }
    }
}

impl<D> StreamConsumer<D> for Consumer {
    type Item = u8;

    fn poll_consume(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        store: StoreContextMut<'_, D>,
        source: Source<'_, u8>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        if self.pause.poll(context).is_pending() {
            return stopped(finish);
        }
        let mut source = source.as_direct(store);
        let result = match self.writer.step(source.remaining()) {
            Ok(written) => {
                source.mark_read(written);
                self.pause.after_step();
                StreamResult::Completed
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                context.waker().wake_by_ref();
                return stopped(finish);
            }
            Err(error) => {
                self.end(Err(newer_code(code(&error))));
                StreamResult::Dropped
            }
        };
        Poll::Ready(Ok(result))
    }
}

/// What a consumer answers that took nothing.
fn stopped(finish: bool) -> Poll<wasmtime::Result<StreamResult>> {
    if finish {
        Poll::Ready(Ok(StreamResult::Cancelled))
    } else {
        Poll::Pending
    }
}

impl Drop for Consumer {
    fn drop(&mut self) {
        self.end(Ok(()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_does_not_want_to_wait_is_let_go() {
        let let_go = stopped(true);
        assert!(matches!(let_go, Poll::Ready(Ok(StreamResult::Cancelled))));
        // Whoever waits must not hear that.
        assert!(stopped(false).is_pending());
    }
}
