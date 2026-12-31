//! What the other tasks ask of the task that owns the world.

use std::sync::Arc;

use parties_perm::Timestamp;
use parties_plugin_api::manifest::PluginId;
use parties_proto::bytes::Bytes;
use parties_proto::ids::{AttachmentId, SessionId, TrackId};
use parties_proto::request::RequestKind;
use parties_proto::snapshot::ReadyFrames;
use parties_proto::transfer::Download;
use parties_proto::v2;
use parties_transport::Refusal;
use parties_transport::handshake::server::AdmissionRequest;
use tokio::sync::{OwnedSemaphorePermit, mpsc, oneshot};

use crate::World;
use crate::model::{PictureHash, PictureType};
use crate::outcome::Outcome;
use crate::plugins::PluginFacts;
use crate::world::{HostError, PluginTicket, UploadTicket};

use super::files::downloads::FileToSend;
use super::media::Peer;
use super::outbox::Outbox;
use super::plugins::PluginStore;
use super::police::RefusalReport;

/// What the token of an upload stream stands for.
pub(crate) enum UploadOf {
    /// A file for the chat.
    Attachment(UploadTicket),
    /// The package of a plugin, and where packages go.
    Plugin(PluginTicket, PluginStore),
}

/// A host action run on the world's thread.
pub(crate) type HostAction = Box<dyn FnOnce(&mut World, Timestamp) -> Outcome + Send>;

/// A refusal of what a stream asks or brings.
pub(super) fn refused(code: v2::StatusCode, message: &str) -> v2::Status {
    v2::Status {
        code: code.into(),
        message: message.to_owned(),
        ..v2::Status::default()
    }
}

/// What a connection asks of the world.
pub(crate) enum Command {
    /// A verified login.
    Admit {
        request: Box<AdmissionRequest>,
        reply: oneshot::Sender<AdmitReply>,
    },
    /// The handshake of an admitted session finished: its media peer.
    Attach { session: SessionId, peer: Arc<Peer> },
    /// The client finished its side of the control stream: the session
    /// leaves (`docs/architecture/03-protocol-v2.md` section 10). The
    /// requests it sent before are ahead of this in the queue. Its
    /// datagrams and other streams are no longer served.
    Leave { session: SessionId },
    /// A request from the control stream.
    Request {
        session: SessionId,
        frame: Box<v2::ClientFrame>,
        kind: Option<RequestKind>,
        /// Held until the request is answered: bounds the requests of a
        /// session in the queue.
        permit: OwnedSemaphorePermit,
    },
    /// A bulk request.
    Bulk {
        session: SessionId,
        frame: Box<v2::ClientFrame>,
        reply: oneshot::Sender<Vec<v2::Response>>,
    },
    /// An upload stream named a token.
    UploadTicket {
        session: SessionId,
        token: [u8; parties_proto::limits::UPLOAD_TOKEN_LEN],
        reply: oneshot::Sender<Result<UploadOf, v2::Status>>,
    },
    /// An upload arrived whole and checked.
    UploadCompleted {
        attachment: AttachmentId,
        media_type: &'static str,
        reply: oneshot::Sender<Result<v2::Attachment, v2::Status>>,
    },
    /// An upload stream ended early; the upload may be resumed.
    UploadInterrupted { attachment: AttachmentId },
    /// An upload was cancelled or failed the checks.
    UploadCancelled { attachment: AttachmentId },
    /// The package of a plugin was read: whether it may go to its place. The
    /// ticket comes back with the answer.
    PluginChecked {
        ticket: PluginTicket,
        facts: Box<PluginFacts>,
        reply: oneshot::Sender<(PluginTicket, Result<(), v2::Status>)>,
    },
    /// The package is in its place: whether the plugin is installed now.
    PluginPlaced {
        ticket: PluginTicket,
        reply: oneshot::Sender<(PluginTicket, Result<PluginId, v2::Status>)>,
    },
    /// A download stream named a file.
    Download {
        session: SessionId,
        wanted: Download,
        reply: oneshot::Sender<Result<FileToSend, v2::Status>>,
    },
    /// Whether the session was asked for the picture with this hash.
    PictureWanted {
        session: SessionId,
        hash: PictureHash,
        reply: oneshot::Sender<bool>,
    },
    /// A picture arrived and passed the checks of the network part.
    PictureStored {
        session: SessionId,
        hash: PictureHash,
        format: PictureType,
        data: Bytes,
        reply: oneshot::Sender<Result<(), HostError>>,
    },
    /// A picture upload stream announced the preview of a track: whether
    /// the server takes one of that track now.
    PreviewTicket {
        session: SessionId,
        track: TrackId,
        reply: oneshot::Sender<Result<(), v2::Status>>,
    },
    /// The preview of a track arrived whole. The answer is its version.
    PreviewStored {
        session: SessionId,
        track: TrackId,
        data: Bytes,
        reply: oneshot::Sender<Result<u32, v2::Status>>,
    },
    /// Frames of a video track were refused for a role limit: its
    /// publisher is told with a `FramesRefused` event.
    FramesRefused { report: RefusalReport },
    /// A host action.
    Host { act: HostAction },
    /// Close every session and stop.
    Shutdown { reply: oneshot::Sender<()> },
}

/// Reports the end of a session to the world when dropped: whether the
/// handshake failed after admission, the connection closed, or the answer
/// of the admission never reached the connection.
#[derive(Debug)]
pub(crate) struct SessionGuard {
    pub(super) session: SessionId,
    pub(super) ended: mpsc::UnboundedSender<SessionId>,
}

impl SessionGuard {
    pub const fn session(&self) -> SessionId {
        self.session
    }
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        // The channel is unbounded, but carries at most one message per
        // session, and sessions are bounded by `max_sessions`. It is closed
        // only when the world has stopped, and then nothing is left to tell.
        let _ = self.ended.send(self.session);
    }
}

/// The answer to an admission.
pub(crate) enum AdmitReply {
    Admitted {
        ok: v2::AuthOk,
        ready: ReadyFrames,
        outbox: Arc<Outbox>,
        guard: SessionGuard,
    },
    Refused(Refusal),
    /// The join policy would admit this newcomer, but it has made all the
    /// members it makes for one address and day.
    TooManyNewcomers,
}
