//! The typed bidirectional streams of a connection
//! (`docs/architecture/03-protocol-v2.md` section 2).

use parties_proto::bytes::BytesMut;
use parties_proto::stream::{StreamDirection, StreamType};

use super::{Connection, IncomingStreamError, OpenStreamError, Side};
use crate::close::{ConnectionLost, lost};
use crate::handshake::server::clamp;
use crate::stream::{RecvStream, SendStream, StreamError, priority, read_stream_type};

impl Connection {
    /// Lets the peer have this many bidirectional streams open at a time from
    /// now on: a client that said in the handshake what it knows may get more
    /// than the others.
    pub fn grant_streams(&self, most: u64) {
        self.inner.set_max_concurrent_bi_streams(clamp(most));
    }

    /// Opens a bulk or file stream, or a page of a plugin: writes its type and
    /// returns the two halves. Only a client opens these. The call waits while
    /// the connection has as many streams open as the server allows.
    ///
    /// # Errors
    ///
    /// [`OpenStreamError::NotAllowed`] on a server, for the control stream
    /// and for a video frame stream.
    pub async fn open_stream(
        &self,
        stream_type: StreamType,
    ) -> Result<(SendStream, RecvStream), OpenStreamError> {
        let allowed = self.side == Side::Client
            && stream_type != StreamType::Control
            && stream_type.direction() == StreamDirection::Bidirectional;
        if !allowed {
            return Err(OpenStreamError::NotAllowed(stream_type));
        }
        let (send, recv) = self.inner.open_bi().await.map_err(StreamError::lost)?;
        let mut send = SendStream::new(send);
        send.set_priority(priority::of(stream_type));
        let mut prefix = BytesMut::with_capacity(8);
        stream_type.encode(&mut prefix);
        send.write_all(&prefix).await?;
        Ok((send, RecvStream::new(recv, self.inner.clone())))
    }

    /// Waits for the next bidirectional stream the peer opens. Its type is
    /// not read yet: see [`IncomingStream::accept`].
    ///
    /// A client grants its server no bidirectional stream, so on a client
    /// this returns only when the connection is gone.
    ///
    /// # Errors
    ///
    /// [`ConnectionLost`] when the connection is gone.
    pub async fn accept_stream(&self) -> Result<IncomingStream, ConnectionLost> {
        let (send, recv) = self.inner.accept_bi().await.map_err(lost)?;
        Ok(IncomingStream {
            send: SendStream::new(send),
            recv: RecvStream::new(recv, self.inner.clone()),
        })
    }
}

/// A bidirectional stream the peer opened, before its type has been read.
#[derive(Debug)]
pub struct IncomingStream {
    send: SendStream,
    recv: RecvStream,
}

impl IncomingStream {
    /// Reads the type of the stream and returns it with the two halves.
    ///
    /// # Errors
    ///
    /// An [`IncomingStreamError`]. The stream has then been reset: a type
    /// this version does not know with `UNKNOWN_STREAM_TYPE`, the control
    /// stream or a video frame stream with `NOT_ALLOWED`. The connection
    /// stays open, and the caller goes on accepting.
    pub async fn accept(self) -> Result<(StreamType, SendStream, RecvStream), IncomingStreamError> {
        let Self { mut send, mut recv } = self;
        let refusal = match read_stream_type(&mut recv).await? {
            Some(Ok(stream_type))
                if stream_type != StreamType::Control
                    && stream_type.direction() == StreamDirection::Bidirectional =>
            {
                send.set_priority(priority::of(stream_type));
                return Ok((stream_type, send, recv));
            }
            Some(Ok(stream_type)) => IncomingStreamError::NotAllowed(stream_type),
            Some(Err(unknown)) => IncomingStreamError::UnknownType(unknown),
            None => IncomingStreamError::Malformed,
        };
        if let Some(code) = refusal.reset_code() {
            send.reset(code);
            recv.stop(code);
        }
        Err(refusal)
    }
}
