//! What the end of a connection means for its session.

use parties_proto::codes::CloseCode;
use parties_transport::{Connection, ConnectionLost, FrameReadError, FrameWriteError, StreamError};

use crate::reconnect::{Verdict, verdict_of_loss};
use crate::state::DisconnectReason;

/// Why a session that does not come back is disconnected, when its
/// connection ended in a way another session would retry on: the close
/// code of the server (`SERVER_SHUTDOWN`, `RATE_LIMITED`, ...) where it
/// sent one. A connection that ended without a word (it timed out, the
/// server lost its state) has no reason of its own among
/// [`DisconnectReason`], because every other session comes back from it;
/// it is reported as [`DisconnectReason::Internal`], "the connection
/// failed".
pub(super) fn reason_of_loss(lost: Option<&ConnectionLost>) -> DisconnectReason {
    match lost {
        Some(ConnectionLost::ClosedByPeer(code)) => DisconnectReason::Closed(*code),
        Some(ConnectionLost::ClosedByPeerUnknown(code)) => DisconnectReason::UnknownClose(*code),
        Some(ConnectionLost::ClosedLocally) => DisconnectReason::Local,
        Some(ConnectionLost::VersionMismatch) => DisconnectReason::Incompatible,
        Some(
            ConnectionLost::TimedOut | ConnectionLost::Reset | ConnectionLost::Transport { .. },
        )
        | None => DisconnectReason::Internal,
    }
}

/// What a failed read of the control stream means.
pub(super) fn read_failed(connection: &Connection, error: &FrameReadError) -> Verdict {
    match error {
        FrameReadError::Stream(StreamError::Connection(lost)) => verdict_of_loss(lost),
        // A frame too long or one that does not decode: the transport has
        // closed the connection with `PROTOCOL_VIOLATION`.
        FrameReadError::Frame(_) | FrameReadError::Truncated => {
            Verdict::Stop(DisconnectReason::ServerFault)
        }
        // The server reset the control stream and kept the connection.
        FrameReadError::Stream(_) => {
            connection.close(CloseCode::ProtocolViolation);
            Verdict::Stop(DisconnectReason::ServerFault)
        }
    }
}

/// What a failed write on the control stream means.
pub(super) fn write_failed(connection: &Connection, error: &FrameWriteError) -> Verdict {
    match error {
        FrameWriteError::Stream(StreamError::Connection(lost)) => verdict_of_loss(lost),
        // The server asked this end to stop sending on the control
        // stream.
        FrameWriteError::Stream(_) => {
            connection.close(CloseCode::ProtocolViolation);
            Verdict::Stop(DisconnectReason::ServerFault)
        }
        // Flushing encodes nothing.
        FrameWriteError::Frame(_) => Verdict::Stop(DisconnectReason::Internal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_that_does_not_come_back_says_what_ended_its_connection() {
        // A close code of the server, whatever a client does after it.
        for code in [
            CloseCode::ServerShutdown,
            CloseCode::RateLimited,
            CloseCode::SlowConsumer,
            CloseCode::AuthTimeout,
        ] {
            assert_eq!(
                reason_of_loss(Some(&ConnectionLost::ClosedByPeer(code))),
                DisconnectReason::Closed(code)
            );
        }
        assert_eq!(
            reason_of_loss(Some(&ConnectionLost::ClosedByPeerUnknown(99))),
            DisconnectReason::UnknownClose(99)
        );
        // A connection that ended without a word has no reason of its own.
        for silent in [
            Some(ConnectionLost::TimedOut),
            Some(ConnectionLost::Reset),
            Some(ConnectionLost::Transport {
                code: 1,
                reason: String::new(),
                by_peer: true,
            }),
            None,
        ] {
            assert_eq!(reason_of_loss(silent.as_ref()), DisconnectReason::Internal);
        }
    }
}
