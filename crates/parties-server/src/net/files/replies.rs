//! What the server says on a transfer stream. A client may give the stream no
//! room for even that, and would keep its place for as long as it is connected.

use parties_proto::codes::StreamResetCode;
use parties_proto::prost::Message;
use parties_transport::{FrameWriter, RecvStream};
use tokio::time::timeout;

use crate::net::limits::TRANSFER_IDLE_TIMEOUT;

/// Writes a frame, for which the client has as long as for a chunk of a file.
/// `false`: the stream is over, and reset if that was why.
pub(in crate::net) async fn say<M: Message>(writer: &mut FrameWriter<M>, frame: &M) -> bool {
    match timeout(TRANSFER_IDLE_TIMEOUT, writer.send(frame)).await {
        Ok(sent) => sent.is_ok(),
        Err(_) => {
            writer.stream_mut().reset(StreamResetCode::Cancelled);
            false
        }
    }
}

/// Writes a reply frame, finishes the server's side and stops the client's
/// with `code`.
pub(in crate::net) async fn answer<M: Message>(
    writer: &mut FrameWriter<M>,
    recv: &mut RecvStream,
    reply: &M,
    code: StreamResetCode,
) {
    if say(writer, reply).await {
        let stream = writer.stream_mut();
        if stream.finish().is_ok() {
            let _ = timeout(TRANSFER_IDLE_TIMEOUT, stream.acknowledged()).await;
        }
    }
    recv.stop(code);
}
