//! The picture upload streams (`0x04`).
//!
//! # Pictures
//!
//! A profile picture is at most [`MAX_PICTURE_LEN`] bytes and is held in
//! memory. Its format and dimensions are read from the image header (the
//! PNG `IHDR` chunk, the JPEG start-of-frame marker) without decoding the
//! image: 256 by 256 pixels of the announced format. The world checks the
//! hash and stores it.
//!
//! # Previews of video tracks
//!
//! The same stream carries the preview picture of a video track
//! (`PictureUploadHeader.preview_track_id`,
//! `docs/architecture/03-protocol-v2.md` section 6.6): a PNG of at most
//! [`MAX_TRACK_PREVIEW_LEN`] bytes, held in memory. The world is asked
//! before a byte is read whether the session publishes the track and may
//! send a preview of it now; the bytes are read up to the announced size
//! and handed to the world, which reads the header of the PNG and keeps
//! them with the track. Nothing is decoded and nothing touches the disk.

use std::sync::atomic::Ordering;

use parties_proto::bytes::BytesMut;
use parties_proto::codes::StreamResetCode;
use parties_proto::frame::FrameCodec;
use parties_proto::ids::{SessionId, TrackId};
use parties_proto::limits::{
    CONTENT_HASH_LEN, MAX_PICTURE_LEN, MAX_TRACK_PREVIEW_LEN, PICTURE_SIDE_PIXELS,
};
use parties_proto::picture::{jpeg_size, png_size};
use parties_proto::transfer;
use parties_proto::v2::{self, PictureFormat};
use parties_transport::{FrameWriter, RecvStream};

use crate::model::{PictureHash, PictureType};
use crate::world::HostError;

use super::Shared;
use super::command::{Command, refused};
use super::files::{Transfer, answer, ask, upload_refused};
use super::limits::TRANSFER_IDLE_TIMEOUT;

/// Why a picture is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureError {
    /// The bytes are not an image of the announced format.
    WrongFormat,
    /// The image is not 256 by 256 pixels.
    WrongSize,
}

/// Checks that `data` is an image of `format` of a profile picture's
/// dimensions, from its header alone.
///
/// # Errors
///
/// A [`PictureError`].
pub fn check_picture(format: PictureFormat, data: &[u8]) -> Result<PictureType, PictureError> {
    let (kind, dimensions) = match format {
        PictureFormat::Png => (PictureType::Png, png_size(data)),
        PictureFormat::Jpeg => (PictureType::Jpeg, jpeg_size(data)),
        _ => return Err(PictureError::WrongFormat),
    };
    let (width, height) = dimensions.ok_or(PictureError::WrongFormat)?;
    if width != PICTURE_SIDE_PIXELS || height != PICTURE_SIDE_PIXELS {
        return Err(PictureError::WrongSize);
    }
    Ok(kind)
}

impl Transfer {
    /// A profile picture upload stream (`0x04`).
    pub async fn picture(mut self) {
        let Some(header) = self.header::<v2::PictureUploadHeader>().await else {
            return;
        };
        let Self {
            shared,
            session,
            send,
            mut recv,
        } = self;
        let refusals = &shared.counters.transfers_refused;
        let mut writer = FrameWriter::<v2::UploadReply>::new(send, FrameCodec::TRANSFER);
        if transfer::is_preview(&header) {
            return preview(&shared, session, &header, &mut writer, &mut recv).await;
        }
        let format = match transfer::check_picture_header(&header) {
            Ok(format) => format,
            Err(error) => {
                refusals.fetch_add(1, Ordering::Relaxed);
                let reply = upload_refused(refused(
                    error.status_code(),
                    "the picture header is not acceptable",
                ));
                return answer(&mut writer, &mut recv, &reply, error.reset_code()).await;
            }
        };
        let Ok(hash) = <[u8; CONTENT_HASH_LEN]>::try_from(&header.sha512[..]) else {
            writer.stream_mut().reset(StreamResetCode::Malformed);
            recv.stop(StreamResetCode::Malformed);
            return;
        };
        let hash = PictureHash(hash);
        let wanted = ask(&shared, |reply| Command::PictureWanted {
            session,
            hash,
            reply,
        })
        .await;
        if wanted != Some(true) {
            refusals.fetch_add(1, Ordering::Relaxed);
            let reply = upload_refused(refused(
                v2::StatusCode::FailedPrecondition,
                "this picture was not asked for",
            ));
            return answer(&mut writer, &mut recv, &reply, StreamResetCode::NotAllowed).await;
        }
        // `check_picture_header` bounded the size by MAX_PICTURE_LEN.
        let size = usize::try_from(header.size).unwrap_or(MAX_PICTURE_LEN);
        let mut data = BytesMut::with_capacity(size);
        let read = loop {
            let want = size.saturating_sub(data.len()).saturating_add(1);
            match tokio::time::timeout(TRANSFER_IDLE_TIMEOUT, recv.read_chunk(want)).await {
                Ok(Ok(Some(chunk))) if data.len() + chunk.len() > size => {
                    break Err(StreamResetCode::TooLarge);
                }
                Ok(Ok(Some(chunk))) => data.extend_from_slice(&chunk),
                Ok(Ok(None)) if data.len() == size => break Ok(()),
                Ok(Ok(None)) => break Err(StreamResetCode::Cancelled),
                Ok(Err(_)) | Err(_) => {
                    writer.stream_mut().reset(StreamResetCode::Cancelled);
                    return;
                }
            }
        };
        shared.traffic.add_in(data.len());
        if let Err(code) = read {
            refusals.fetch_add(1, Ordering::Relaxed);
            let reply = upload_refused(refused(
                v2::StatusCode::Invalid,
                "the picture is not as long as announced",
            ));
            return answer(&mut writer, &mut recv, &reply, code).await;
        }
        let Ok(kind) = check_picture(format, &data) else {
            refusals.fetch_add(1, Ordering::Relaxed);
            let reply = upload_refused(refused(
                v2::StatusCode::Invalid,
                "not a 256 by 256 picture of the announced format",
            ));
            return answer(&mut writer, &mut recv, &reply, StreamResetCode::NotAllowed).await;
        };
        let data = data.freeze();
        let result = ask(&shared, |reply| Command::PictureStored {
            session,
            hash,
            format: kind,
            data,
            reply,
        })
        .await;
        let reply = match result {
            None => return,
            Some(Ok(())) => v2::UploadReply {
                kind: Some(v2::upload_reply::Kind::Completed(
                    v2::UploadCompleted::default(),
                )),
            },
            Some(Err(error)) => {
                refusals.fetch_add(1, Ordering::Relaxed);
                let code = match error {
                    HostError::Invalid => v2::StatusCode::Invalid,
                    HostError::LimitExceeded => v2::StatusCode::LimitExceeded,
                    HostError::FailedPrecondition => v2::StatusCode::FailedPrecondition,
                    _ => v2::StatusCode::Internal,
                };
                upload_refused(refused(code, "the picture was not stored"))
            }
        };
        answer(&mut writer, &mut recv, &reply, StreamResetCode::Cancelled).await;
    }
}

/// The preview picture of a video track on a picture upload stream: asks
/// the world whether the session may send one of that track now, reads
/// the announced bytes into memory, and hands them to the world.
async fn preview(
    shared: &Shared,
    session: SessionId,
    header: &v2::PictureUploadHeader,
    writer: &mut FrameWriter<v2::UploadReply>,
    recv: &mut RecvStream,
) {
    let refusals = &shared.counters.transfers_refused;
    let track = match transfer::check_preview_header(header) {
        Ok(track) => TrackId(track),
        Err(error) => {
            refusals.fetch_add(1, Ordering::Relaxed);
            let reply = upload_refused(refused(
                error.status_code(),
                "the header of the preview is not acceptable",
            ));
            return answer(writer, recv, &reply, error.reset_code()).await;
        }
    };
    let ticket = ask(shared, |reply| Command::PreviewTicket {
        session,
        track,
        reply,
    })
    .await;
    match ticket {
        None => return,
        Some(Ok(())) => {}
        Some(Err(status)) => {
            refusals.fetch_add(1, Ordering::Relaxed);
            return answer(
                writer,
                recv,
                &upload_refused(status),
                StreamResetCode::NotAllowed,
            )
            .await;
        }
    }
    // `check_preview_header` bounded the size by MAX_TRACK_PREVIEW_LEN.
    let size = usize::try_from(header.size).unwrap_or(MAX_TRACK_PREVIEW_LEN);
    let mut data = BytesMut::with_capacity(size);
    let read = loop {
        let want = size.saturating_sub(data.len()).saturating_add(1);
        match tokio::time::timeout(TRANSFER_IDLE_TIMEOUT, recv.read_chunk(want)).await {
            Ok(Ok(Some(chunk))) if data.len() + chunk.len() > size => {
                break Err(StreamResetCode::TooLarge);
            }
            Ok(Ok(Some(chunk))) => data.extend_from_slice(&chunk),
            Ok(Ok(None)) if data.len() == size => break Ok(()),
            Ok(Ok(None)) => break Err(StreamResetCode::Cancelled),
            Ok(Err(_)) | Err(_) => {
                writer.stream_mut().reset(StreamResetCode::Cancelled);
                return;
            }
        }
    };
    shared.traffic.add_in(data.len());
    if let Err(code) = read {
        refusals.fetch_add(1, Ordering::Relaxed);
        let reply = upload_refused(refused(
            v2::StatusCode::Invalid,
            "the preview is not as long as announced",
        ));
        return answer(writer, recv, &reply, code).await;
    }
    let stored = ask(shared, |reply| Command::PreviewStored {
        session,
        track,
        data: data.freeze(),
        reply,
    })
    .await;
    let reply = match stored {
        None => return,
        Some(Ok(_)) => v2::UploadReply {
            kind: Some(v2::upload_reply::Kind::Completed(
                v2::UploadCompleted::default(),
            )),
        },
        Some(Err(status)) => {
            refusals.fetch_add(1, Ordering::Relaxed);
            upload_refused(status)
        }
    };
    answer(writer, recv, &reply, StreamResetCode::Cancelled).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut data = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        data.extend_from_slice(&width.to_be_bytes());
        data.extend_from_slice(&height.to_be_bytes());
        data.extend_from_slice(&[8, 2, 0, 0, 0]);
        data
    }

    fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut data = vec![0xff, 0xd8];
        // An APP0 segment of 16 bytes, then SOF0.
        data.extend_from_slice(&[0xff, 0xe0, 0x00, 0x10]);
        data.extend_from_slice(&[0; 14]);
        data.extend_from_slice(&[0xff, 0xc0, 0x00, 0x11, 0x08]);
        data.extend_from_slice(&height.to_be_bytes());
        data.extend_from_slice(&width.to_be_bytes());
        data.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
        data
    }

    #[test]
    fn a_picture_is_checked_by_its_header() {
        assert_eq!(
            check_picture(PictureFormat::Png, &png(256, 256)),
            Ok(PictureType::Png)
        );
        assert_eq!(
            check_picture(PictureFormat::Png, &png(512, 256)),
            Err(PictureError::WrongSize)
        );
        assert_eq!(
            check_picture(PictureFormat::Jpeg, &jpeg(256, 256)),
            Ok(PictureType::Jpeg)
        );
        assert_eq!(
            check_picture(PictureFormat::Jpeg, &jpeg(256, 255)),
            Err(PictureError::WrongSize)
        );
        // The wrong format, and garbage.
        assert_eq!(
            check_picture(PictureFormat::Jpeg, &png(256, 256)),
            Err(PictureError::WrongFormat)
        );
        assert_eq!(
            check_picture(PictureFormat::Png, b"\x89PNG"),
            Err(PictureError::WrongFormat)
        );
    }
}
