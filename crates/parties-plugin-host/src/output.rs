//! Standard output and error, in both versions of WASI. They are never full:
//! what goes beyond the bounds of the log is left out of it.

use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, ready};
use std::time::Instant;

use async_trait::async_trait;
use bytes::Bytes;
use tokio::io::AsyncWrite;
use wasmtime_wasi::cli::{IsTerminal, StdoutStream};
use wasmtime_wasi::p2::{OutputStream, Pollable, StreamError};

use crate::limits::FILE_STEP;
use crate::log::{LineWriter, Log, LogSource};
use crate::pause::Pause;

/// One of the two. All streams a plugin opens on it write the same lines.
#[derive(Clone)]
pub(crate) struct Output {
    lines: Arc<Mutex<LineWriter>>,
}

impl Output {
    pub(crate) fn new(log: Arc<Log>, source: LogSource) -> Self {
        Self {
            lines: Arc::new(Mutex::new(LineWriter::new(log, source))),
        }
    }

    fn write(&self, bytes: &[u8]) {
        let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        lines.write(bytes, Instant::now());
    }
}

impl IsTerminal for Output {
    fn is_terminal(&self) -> bool {
        false
    }
}

impl StdoutStream for Output {
    fn async_stream(&self) -> Box<dyn AsyncWrite + Send + Sync> {
        Box::new(Newer {
            output: self.clone(),
            pause: Pause::default(),
        })
    }

    fn p2_stream(&self) -> Box<dyn OutputStream> {
        Box::new(self.clone())
    }
}

/// A stream on it in WASI 0.3.
struct Newer {
    output: Output,
    pause: Pause,
}

impl AsyncWrite for Newer {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        ready!(self.pause.poll(context));
        let bytes = &bytes[..bytes.len().min(FILE_STEP)];
        self.output.write(bytes);
        self.pause.after_step();
        Poll::Ready(Ok(bytes.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(
        self: Pin<&mut Self>,
        _context: &mut Context<'_>,
    ) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

#[async_trait]
impl Pollable for Output {
    async fn ready(&mut self) {}
}

#[async_trait]
impl OutputStream for Output {
    fn write(&mut self, bytes: Bytes) -> Result<(), StreamError> {
        Self::write(self, &bytes);
        Ok(())
    }

    fn flush(&mut self) -> Result<(), StreamError> {
        Ok(())
    }

    fn check_write(&mut self) -> Result<usize, StreamError> {
        Ok(FILE_STEP)
    }
}
