//! How a session leaves its server.

use parties_proto::codes::CloseCode;
use parties_proto::v2::ServerFrame;
use parties_transport::{ConnectionLost, FrameReadError, FrameReader, StreamError};
use tokio::time::timeout;

use crate::limits::LEAVE_TIMEOUT;
use crate::session::wire::Live;

/// Leaves the server (`docs/architecture/03-protocol-v2.md` section 10):
/// writes what is still queued on the control stream, finishes it, and
/// waits for the server to end its side, which it does once the session
/// is over there. Then the connection is closed with `NORMAL`. All of it
/// takes at most [`LEAVE_TIMEOUT`]; a server that does not answer in that
/// time is closed on all the same.
///
/// This end of the server's side is the answer to the leave, and only
/// here is it read so: an end of the control stream the session did not
/// ask for is the server's own stop, which the serve loop waits out
/// ([`CONTROL_END_GRACE`](crate::limits::CONTROL_END_GRACE)).
pub(super) async fn leave(live: &mut Live, control_rx: &mut FrameReader<ServerFrame>) {
    let answered = timeout(LEAVE_TIMEOUT, async {
        if live.control.flush().await.is_err() || live.control.stream_mut().finish().is_err() {
            // The stream is gone, and the connection with it.
            return false;
        }
        loop {
            match control_rx.next().await {
                // What the server still had queued: the session is
                // leaving, and its requests fail with `Disconnected`.
                Ok(Some(_)) => {}
                Ok(None) => return true,
                // The server closed the connection right after its end,
                // before the end was read: the session is over there too.
                Err(FrameReadError::Stream(StreamError::Connection(lost))) => {
                    return lost == ConnectionLost::ClosedByPeer(CloseCode::Normal);
                }
                Err(_) => return false,
            }
        }
    })
    .await
    .unwrap_or(false);
    tracing::debug!(answered, "the session left the server");
    live.connection.close(CloseCode::Normal);
}
