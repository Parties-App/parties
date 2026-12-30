//! Sending a picture: that of the user or of the server, and the preview of a
//! share.

use parties_proto::bytes::Bytes;
use parties_proto::request::RequestKind;
use parties_proto::stream::StreamType;
use parties_proto::transfer;
use parties_proto::v2::{PictureFormat, PictureUploadHeader, UploadReply, upload_reply};
use parties_transport::Connection;

use super::{Hash, StreamFailure, moving, open, refused, write_header};
use crate::transfer::TransferError;

/// Sends the user's profile picture on a picture upload stream
/// (`docs/architecture/13-profiles-access-and-hardware-keys.md`
/// section 3.2).
pub(crate) async fn upload_picture(
    connection: Connection,
    sha512: Hash,
    format: PictureFormat,
    bytes: Bytes,
) -> Result<(), StreamFailure> {
    let (mut send, mut replies) = open(&connection, StreamType::PictureUpload).await?;
    let header = PictureUploadHeader {
        sha512: Bytes::copy_from_slice(&sha512),
        format: format as i32,
        size: u32::try_from(bytes.len()).map_err(|_| TransferError::Malformed)?,
        preview_track_id: 0,
    };
    write_header(&mut send, &header).await?;
    moving(send.write_chunk(bytes)).await?;
    send.finish().map_err(StreamFailure::from)?;
    loop {
        match replies
            .frame::<UploadReply>()
            .await?
            .and_then(|reply| reply.kind)
        {
            Some(upload_reply::Kind::Accepted(_)) => {}
            Some(upload_reply::Kind::Completed(_)) => return Ok(()),
            Some(upload_reply::Kind::Refused(status)) => {
                return Err(refused(&status, RequestKind::UpdateProfile));
            }
            None => return Err(TransferError::Malformed.into()),
        }
    }
}

/// Sends a preview picture of a share of the user: a picture upload
/// stream whose header names the track
/// (`docs/architecture/03-protocol-v2.md` section 6.6). The server keeps
/// it in memory for the members who do not watch the stream.
pub(crate) async fn upload_preview(
    connection: Connection,
    track_id: u32,
    png: Bytes,
) -> Result<(), StreamFailure> {
    let size = u32::try_from(png.len()).map_err(|_| TransferError::Malformed)?;
    let (mut send, mut replies) = open(&connection, StreamType::PictureUpload).await?;
    write_header(&mut send, &transfer::preview_header(track_id, size)).await?;
    moving(send.write_chunk(png)).await?;
    send.finish().map_err(StreamFailure::from)?;
    loop {
        match replies
            .frame::<UploadReply>()
            .await?
            .and_then(|reply| reply.kind)
        {
            Some(upload_reply::Kind::Accepted(_)) => {}
            Some(upload_reply::Kind::Completed(_)) => return Ok(()),
            Some(upload_reply::Kind::Refused(status)) => {
                return Err(refused(&status, RequestKind::PublishTrack));
            }
            None => return Err(TransferError::Malformed.into()),
        }
    }
}
