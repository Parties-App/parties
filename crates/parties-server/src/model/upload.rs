//! An upload that is not yet part of a message.

use parties_perm::{ChannelId, Timestamp, UserId};
use parties_proto::ids::AttachmentId;
use parties_proto::limits::{CONTENT_HASH_LEN, UPLOAD_TOKEN_LEN};

/// An upload that is announced or finished and that no message names yet
/// (`docs/architecture/03-protocol-v2.md` section 7). The bytes are a file
/// of the network part, named by the attachment id; this is the record the
/// world accounts with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingUpload {
    /// The attachment the upload becomes.
    pub id: AttachmentId,
    /// The channel the file was announced for.
    pub channel: ChannelId,
    /// The member who announced it.
    pub uploader: UserId,
    /// The file name, cleaned.
    pub name: String,
    /// The exact length of the file in bytes.
    pub size: u64,
    /// The media type: what the uploader claimed until the upload is
    /// complete, what the server found in the content afterwards.
    pub media_type: String,
    /// SHA-512 of the file, as announced.
    pub sha512: [u8; CONTENT_HASH_LEN],
    /// The size in pixels the uploader stated; 0 when unknown.
    pub width: u32,
    /// See `width`.
    pub height: u32,
    /// The token that opens the upload stream.
    pub token: [u8; UPLOAD_TOKEN_LEN],
    /// Every byte arrived and passed the checks of the network part.
    pub complete: bool,
    /// When the upload was announced. The daily quota counts from here.
    pub created_at: Timestamp,
    /// When a stream last carried the token, or when the upload completed:
    /// what the two lifetimes of an upload count from.
    pub touched_at: Timestamp,
}
