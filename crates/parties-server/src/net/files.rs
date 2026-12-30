//! Attachments on disk and the transfer streams
//! (`docs/architecture/03-protocol-v2.md` section 7,
//! `docs/architecture/06-server-design.md` section 7).
//!
//! # Layout
//!
//! `files/<xx>/<id>` holds a finished attachment, where `<id>` is the
//! attachment id in 16 hexadecimal digits and `<xx>` its last two; an
//! upload under way is `tmp/<id>.part`, `tmp/` next to `files/` (section
//! 7.3). Nothing a client sends
//! becomes part of a path: the names are the world's ids.
//!
//! # Uploads
//!
//! The stream names an upload token; the world says which upload it is,
//! with its exact size and SHA-512. The bytes go to the part file as they
//! arrive, one chunk of [`TRANSFER_CHUNK_LEN`] at a time, and into the hash;
//! one byte more than announced refuses the upload at once. A resumed
//! upload hashes what the part file holds first, then continues from its
//! end. When every byte is there and the client finished, the hash is
//! compared, the media type is sniffed from the first bytes, and the part
//! file becomes the attachment. A wrong hash or a short stream is refused
//! and the upload cancelled; a stream that breaks or idles leaves the part
//! file for a resume.
//!
//! The same stream carries the package of a plugin ([`super::plugins`]). What
//! arrives on a picture stream is in [`super::pictures`].

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use parties_proto::bytes::{Bytes, BytesMut};
use parties_proto::codes::StreamResetCode;
use parties_proto::frame::{FrameCodec, peek_frame};
use parties_proto::ids::{AttachmentId, SessionId};
use parties_proto::limits::{CONTENT_HASH_LEN, MAX_TRANSFER_FRAME_LEN, TRANSFER_CHUNK_LEN};
use parties_proto::prost::Message;
use parties_proto::transfer::{self, TransferProgress};
use parties_proto::v2;
use parties_transport::{FrameWriter, RecvStream, SendStream, StreamError};
use sha2::{Digest, Sha512};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::oneshot;

use super::Shared;
use super::command::{Command, UploadOf, refused};
use super::limits::{STREAM_HEADER_TIMEOUT, TRANSFER_IDLE_TIMEOUT};

/// The attachments of a server on disk. See the
/// [module documentation](self).
#[derive(Debug)]
pub struct FileStore {
    root: PathBuf,
    tmp: PathBuf,
}

impl FileStore {
    /// The store under `root`, with uploads under way in `tmp`; both are
    /// made if they do not exist. `tmp` must be on the same volume as
    /// `root`: a finished upload is renamed into place.
    ///
    /// # Errors
    ///
    /// When the directories cannot be made.
    pub fn open(root: &Path, tmp: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(root)?;
        std::fs::create_dir_all(tmp)?;
        Ok(Self {
            root: root.to_path_buf(),
            tmp: tmp.to_path_buf(),
        })
    }

    /// Where a finished attachment is.
    #[must_use]
    pub fn path(&self, attachment: AttachmentId) -> PathBuf {
        self.root.join(attachment_file(attachment))
    }

    /// Where an upload under way is.
    #[must_use]
    pub fn part_path(&self, attachment: AttachmentId) -> PathBuf {
        self.tmp.join(format!("{:016x}.part", attachment.0))
    }

    /// Removes an attachment and its part file, if they exist.
    pub fn remove(&self, attachment: AttachmentId) {
        for path in [self.path(attachment), self.part_path(attachment)] {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    tracing::warn!(%error, attachment = attachment.0, "a file cannot be removed")
                }
            }
        }
    }
}

/// Where the file of an attachment is inside `files/`: `<xx>/<id>`, the id
/// in sixteen hexadecimal digits under a directory named by its last two.
/// The low digits of an id spread evenly, so `files/` holds at most 256
/// directories.
#[must_use]
pub fn attachment_file(attachment: AttachmentId) -> PathBuf {
    let name = format!("{:016x}", attachment.0);
    let prefix = name.get(14..).unwrap_or("00").to_owned();
    Path::new(&prefix).join(name)
}

/// How many first bytes of a file [`sniff_media_type`] looks at.
pub const SNIFF_LEN: usize = 16;

/// The media type of a file, from its first bytes. Only formats that say
/// what they are in their first [`SNIFF_LEN`] bytes are named; anything
/// else is `application/octet-stream`.
#[must_use]
pub fn sniff_media_type(head: &[u8]) -> &'static str {
    const SIGNATURES: &[(&[u8], &str)] = &[
        (b"\x89PNG\r\n\x1a\n", "image/png"),
        (b"\xff\xd8\xff", "image/jpeg"),
        (b"GIF87a", "image/gif"),
        (b"GIF89a", "image/gif"),
        (b"%PDF-", "application/pdf"),
        (b"PK\x03\x04", "application/zip"),
        (b"\x1a\x45\xdf\xa3", "video/webm"),
        (b"OggS", "audio/ogg"),
        (b"fLaC", "audio/flac"),
        (b"ID3", "audio/mpeg"),
        (b"\x1f\x8b", "application/gzip"),
        (b"7z\xbc\xaf\x27\x1c", "application/x-7z-compressed"),
    ];
    for (signature, media_type) in SIGNATURES {
        if head.starts_with(signature) {
            return media_type;
        }
    }
    if head.len() >= 12 && head.starts_with(b"RIFF") {
        match head.get(8..12) {
            Some(b"WEBP") => return "image/webp",
            Some(b"WAVE") => return "audio/wav",
            _ => {}
        }
    }
    if head.get(4..8) == Some(b"ftyp") {
        return "video/mp4";
    }
    "application/octet-stream"
}

/// Reads exactly one frame from `recv`, and not one byte more: the bytes of
/// a file follow the header of a transfer stream unframed.
async fn read_header<M: Message + Default>(recv: &mut RecvStream) -> Result<M, StreamResetCode> {
    let mut buffer = BytesMut::new();
    loop {
        let wanted = match peek_frame(&buffer, MAX_TRANSFER_FRAME_LEN) {
            Ok(Some(_)) => break,
            // The length prefix is incomplete: one byte at a time.
            Ok(None) if buffer.len() < 8 && peek_len(&buffer).is_none() => 1,
            Ok(None) => {
                let (prefix, len) = peek_len(&buffer).ok_or(StreamResetCode::Malformed)?;
                (prefix + len).saturating_sub(buffer.len()).max(1)
            }
            Err(_) => return Err(StreamResetCode::TooLarge),
        };
        match recv.read_chunk(wanted).await {
            Ok(Some(chunk)) => buffer.extend_from_slice(&chunk),
            Ok(None) | Err(_) => return Err(StreamResetCode::Malformed),
        }
    }
    FrameCodec::TRANSFER
        .decode_message::<M>(&mut buffer)
        .ok()
        .flatten()
        .ok_or(StreamResetCode::Malformed)
}

/// The length prefix of a frame: its own length and the message length.
fn peek_len(buffer: &[u8]) -> Option<(usize, usize)> {
    let (len, prefix) = parties_proto::varint::VarInt::decode(buffer).ok()?;
    Some((prefix, usize::try_from(len.get()).ok()?))
}

/// How an upload stream ended.
pub(super) enum UploadEnd {
    /// Every byte arrived and checked.
    Complete,
    /// Refused: the reply says why, the upload is cancelled.
    Refused(v2::Status, StreamResetCode),
    /// Broken off: the upload can be resumed.
    Interrupted,
    /// Cancelled by the client or the world.
    Cancelled,
}

/// One transfer stream.
pub(super) struct Transfer {
    pub shared: Arc<Shared>,
    pub session: SessionId,
    pub send: SendStream,
    pub recv: RecvStream,
}

pub(super) async fn ask<T>(
    shared: &Shared,
    command: impl FnOnce(oneshot::Sender<T>) -> Command,
) -> Option<T> {
    let (reply, answer) = oneshot::channel();
    shared.world.send(command(reply)).await.ok()?;
    answer.await.ok()
}

/// Writes a reply frame, finishes the server's side and stops the client's
/// with `code`.
pub(super) async fn answer<M: Message>(
    writer: &mut FrameWriter<M>,
    recv: &mut RecvStream,
    reply: &M,
    code: StreamResetCode,
) {
    if writer.send(reply).await.is_ok() {
        let stream = writer.stream_mut();
        if stream.finish().is_ok() {
            let _ = tokio::time::timeout(TRANSFER_IDLE_TIMEOUT, stream.acknowledged()).await;
        }
    }
    recv.stop(code);
}

pub(super) fn upload_refused(status: v2::Status) -> v2::UploadReply {
    v2::UploadReply {
        kind: Some(v2::upload_reply::Kind::Refused(status)),
    }
}

fn download_refused(status: v2::Status) -> v2::DownloadReply {
    v2::DownloadReply {
        kind: Some(v2::download_reply::Kind::Refused(status)),
    }
}

impl Transfer {
    /// Reads the header of the stream within its deadline, or resets it.
    pub(super) async fn header<M: Message + Default>(&mut self) -> Option<M> {
        let code =
            match tokio::time::timeout(STREAM_HEADER_TIMEOUT, read_header::<M>(&mut self.recv))
                .await
            {
                Ok(Ok(header)) => return Some(header),
                Ok(Err(code)) => code,
                Err(_) => StreamResetCode::Cancelled,
            };
        self.shared
            .counters
            .transfers_refused
            .fetch_add(1, Ordering::Relaxed);
        self.send.reset(code);
        self.recv.stop(code);
        None
    }

    /// An upload stream (`0x02`).
    pub async fn upload(mut self) {
        let Some(header) = self.header::<v2::UploadHeader>().await else {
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
        let Ok(token) = transfer::upload_token(&header) else {
            refusals.fetch_add(1, Ordering::Relaxed);
            let reply = upload_refused(refused(v2::StatusCode::Invalid, "malformed upload token"));
            return answer(&mut writer, &mut recv, &reply, StreamResetCode::NotAllowed).await;
        };
        let ticket = ask(&shared, |reply| Command::UploadTicket {
            session,
            token,
            reply,
        })
        .await;
        let ticket = match ticket {
            Some(Ok(UploadOf::Attachment(ticket))) => ticket,
            Some(Ok(UploadOf::Plugin(ticket, store))) => {
                return super::plugins::upload(&shared, store, ticket, &mut writer, &mut recv)
                    .await;
            }
            Some(Err(status)) => {
                refusals.fetch_add(1, Ordering::Relaxed);
                let reply = upload_refused(status);
                return answer(&mut writer, &mut recv, &reply, StreamResetCode::NotAllowed).await;
            }
            None => return,
        };
        let attachment = ticket.attachment;
        let Some(carried) = shared.start_upload(attachment) else {
            refusals.fetch_add(1, Ordering::Relaxed);
            let reply = upload_refused(refused(
                v2::StatusCode::Conflict,
                "another stream carries this upload",
            ));
            return answer(&mut writer, &mut recv, &reply, StreamResetCode::NotAllowed).await;
        };
        let expected = Expected {
            attachment: Some(attachment.0),
            part: shared.files.part_path(attachment),
            size: ticket.size,
            sha512: ticket.sha512,
        };
        let end = tokio::select! {
            end = receive(&shared, &expected, header.resume, &mut writer, &mut recv) => end,
            () = carried.cancel.notified() => UploadEnd::Cancelled,
        };
        drop(carried);
        match end {
            UploadEnd::Complete => complete(&shared, attachment, &mut writer, &mut recv).await,
            UploadEnd::Refused(status, code) => {
                refusals.fetch_add(1, Ordering::Relaxed);
                let _ = shared
                    .world
                    .send(Command::UploadCancelled { attachment })
                    .await;
                answer(&mut writer, &mut recv, &upload_refused(status), code).await;
            }
            UploadEnd::Interrupted => {
                let _ = shared
                    .world
                    .send(Command::UploadInterrupted { attachment })
                    .await;
                writer.stream_mut().reset(StreamResetCode::Cancelled);
                recv.stop(StreamResetCode::Cancelled);
            }
            UploadEnd::Cancelled => {
                let _ = shared
                    .world
                    .send(Command::UploadCancelled { attachment })
                    .await;
                writer.stream_mut().reset(StreamResetCode::Cancelled);
                recv.stop(StreamResetCode::Cancelled);
            }
        }
    }

    /// A download stream (`0x03`).
    pub async fn download(mut self) {
        let Some(header) = self.header::<v2::DownloadHeader>().await else {
            return;
        };
        let Self {
            shared,
            session,
            send,
            mut recv,
        } = self;
        let refusals = &shared.counters.transfers_refused;
        let mut writer = FrameWriter::<v2::DownloadReply>::new(send, FrameCodec::TRANSFER);
        let attachment = AttachmentId(header.attachment_id);
        let ticket = ask(&shared, |reply| Command::DownloadTicket {
            session,
            attachment,
            reply,
        })
        .await;
        let ticket = match ticket {
            Some(Ok(ticket)) => ticket,
            Some(Err(status)) => {
                refusals.fetch_add(1, Ordering::Relaxed);
                let reply = download_refused(status);
                return answer(&mut writer, &mut recv, &reply, StreamResetCode::NotAllowed).await;
            }
            None => return,
        };
        let Ok(mut progress) = TransferProgress::new(ticket.size, header.offset) else {
            refusals.fetch_add(1, Ordering::Relaxed);
            let reply = download_refused(refused(
                v2::StatusCode::Invalid,
                "the offset is beyond the end",
            ));
            return answer(&mut writer, &mut recv, &reply, StreamResetCode::NotAllowed).await;
        };
        let opened = tokio::fs::File::open(shared.files.path(attachment)).await;
        let mut file = match opened {
            Ok(file) => file,
            Err(_) => {
                tracing::error!(
                    attachment = attachment.0,
                    "an attachment is missing from the file store"
                );
                let reply =
                    download_refused(refused(v2::StatusCode::Internal, "the file is missing"));
                return answer(&mut writer, &mut recv, &reply, StreamResetCode::NotAllowed).await;
            }
        };
        if file.seek(io::SeekFrom::Start(header.offset)).await.is_err() {
            writer.stream_mut().reset(StreamResetCode::Cancelled);
            return;
        }
        let accepted = v2::DownloadReply {
            kind: Some(v2::download_reply::Kind::Accepted(v2::DownloadAccepted {
                size: ticket.size,
                offset: header.offset,
                sha512: Bytes::copy_from_slice(&ticket.sha512),
            })),
        };
        if writer.send(&accepted).await.is_err() {
            return;
        }
        let send = writer.stream_mut();
        let mut buffer = vec![0_u8; TRANSFER_CHUNK_LEN];
        while !progress.is_complete() {
            let want = progress.next_chunk_len().min(buffer.len());
            let Some(slice) = buffer.get_mut(..want) else {
                return send.reset(StreamResetCode::Cancelled);
            };
            let read = match file.read(slice).await {
                Ok(0) | Err(_) => {
                    tracing::error!(
                        attachment = attachment.0,
                        "an attachment is shorter than its record"
                    );
                    return send.reset(StreamResetCode::Cancelled);
                }
                Ok(read) => read,
            };
            let chunk = Bytes::copy_from_slice(slice.get(..read).unwrap_or_default());
            let written =
                tokio::time::timeout(TRANSFER_IDLE_TIMEOUT, send.write_chunk(chunk)).await;
            if !matches!(written, Ok(Ok(()))) {
                return send.reset(StreamResetCode::Cancelled);
            }
            if progress.advance(read).is_err() {
                return send.reset(StreamResetCode::Cancelled);
            }
        }
        if send.finish().is_ok() {
            let _ = tokio::time::timeout(TRANSFER_IDLE_TIMEOUT, send.acknowledged()).await;
        }
        recv.stop(StreamResetCode::Cancelled);
    }
}

/// What an upload was announced as, and where it is written.
pub(super) struct Expected {
    /// Whose file it is, for the log. A package has no attachment.
    pub attachment: Option<u64>,
    pub part: PathBuf,
    pub size: u64,
    pub sha512: [u8; CONTENT_HASH_LEN],
}

/// Receives the bytes of an upload into its part file.
pub(super) async fn receive(
    shared: &Shared,
    expected: &Expected,
    resume: bool,
    writer: &mut FrameWriter<v2::UploadReply>,
    recv: &mut RecvStream,
) -> UploadEnd {
    let attachment = expected.attachment;
    let opened = tokio::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&expected.part)
        .await;
    let mut file = match opened {
        Ok(file) => file,
        Err(error) => {
            tracing::error!(attachment, %error, "an upload's part file cannot be opened");
            return UploadEnd::Interrupted;
        }
    };
    // A resume continues after what the part file holds, which is hashed
    // again; a new start, or a part longer than the file, starts over.
    let mut hash = Sha512::new();
    let mut offset = 0_u64;
    if resume {
        let held = file.metadata().await.map_or(0, |meta| meta.len());
        if held <= expected.size {
            match hash_prefix(&mut file, held, &mut hash).await {
                Ok(()) => offset = held,
                Err(_) => hash = Sha512::new(),
            }
        }
    }
    if offset == 0 && (file.set_len(0).await.is_err() || file.rewind().await.is_err()) {
        return UploadEnd::Interrupted;
    }
    if file.seek(io::SeekFrom::Start(offset)).await.is_err() {
        return UploadEnd::Interrupted;
    }
    let Ok(mut progress) = TransferProgress::new(expected.size, offset) else {
        return UploadEnd::Interrupted;
    };
    let accepted = v2::UploadReply {
        kind: Some(v2::upload_reply::Kind::Accepted(v2::UploadAccepted {
            offset,
        })),
    };
    if writer.send(&accepted).await.is_err() {
        return UploadEnd::Interrupted;
    }

    let end = loop {
        // One byte more than what is left: an overrun shows at once.
        let want = progress.next_chunk_len().max(1);
        let chunk = match tokio::time::timeout(TRANSFER_IDLE_TIMEOUT, recv.read_chunk(want)).await {
            Err(_) => break UploadEnd::Interrupted,
            Ok(Err(StreamError::Reset(StreamResetCode::Cancelled))) => break UploadEnd::Cancelled,
            Ok(Err(_)) => break UploadEnd::Interrupted,
            Ok(Ok(chunk)) => chunk,
        };
        let Some(chunk) = chunk else {
            // The client finished its side.
            break if progress.finish().is_ok() {
                UploadEnd::Complete
            } else {
                UploadEnd::Refused(
                    refused(v2::StatusCode::Invalid, "the stream ended before the file"),
                    StreamResetCode::Cancelled,
                )
            };
        };
        if let Err(error) = progress.advance(chunk.len()) {
            break UploadEnd::Refused(
                refused(error.status_code(), "more bytes than announced"),
                error.reset_code(),
            );
        }
        shared.traffic.add_in(chunk.len());
        hash.update(&chunk);
        if let Err(error) = file.write_all(&chunk).await {
            tracing::error!(attachment, %error, "an upload cannot be written");
            break UploadEnd::Interrupted;
        }
    };
    let flushed = file.flush().await.is_ok() && file.sync_data().await.is_ok();
    match end {
        UploadEnd::Complete if !flushed => UploadEnd::Interrupted,
        UploadEnd::Complete => {
            let digest: [u8; CONTENT_HASH_LEN] = hash.finalize().into();
            if digest == expected.sha512 {
                UploadEnd::Complete
            } else {
                UploadEnd::Refused(
                    refused(
                        v2::StatusCode::Invalid,
                        "the file does not have the announced hash",
                    ),
                    StreamResetCode::Malformed,
                )
            }
        }
        other => other,
    }
}

/// The part file is whole and checked: it becomes the attachment, and the
/// client is told.
async fn complete(
    shared: &Shared,
    attachment: AttachmentId,
    writer: &mut FrameWriter<v2::UploadReply>,
    recv: &mut RecvStream,
) {
    let part = shared.files.part_path(attachment);
    let path = shared.files.path(attachment);
    let mut head = [0_u8; SNIFF_LEN];
    let head_len = match tokio::fs::File::open(&part).await {
        Ok(mut file) => read_up_to(&mut file, &mut head).await,
        Err(_) => 0,
    };
    let media_type = sniff_media_type(head.get(..head_len).unwrap_or_default());
    let moved = match path.parent() {
        Some(parent) => tokio::fs::create_dir_all(parent).await.is_ok(),
        None => false,
    } && tokio::fs::rename(&part, &path).await.is_ok();
    if !moved {
        tracing::error!(
            attachment = attachment.0,
            "an upload cannot be moved into the file store"
        );
        let _ = shared
            .world
            .send(Command::UploadInterrupted { attachment })
            .await;
        writer.stream_mut().reset(StreamResetCode::Cancelled);
        return;
    }
    let result = ask(shared, |reply| Command::UploadCompleted {
        attachment,
        media_type,
        reply,
    })
    .await;
    let reply = match result {
        None => return,
        Some(Ok(file)) => v2::UploadReply {
            kind: Some(v2::upload_reply::Kind::Completed(v2::UploadCompleted {
                attachment: Some(file),
                ..v2::UploadCompleted::default()
            })),
        },
        // The record is gone; the world's task removed the file.
        Some(Err(status)) => upload_refused(status),
    };
    answer(writer, recv, &reply, StreamResetCode::Cancelled).await;
}

/// Hashes the first `len` bytes of `file`, a chunk at a time.
async fn hash_prefix(file: &mut tokio::fs::File, len: u64, hash: &mut Sha512) -> io::Result<()> {
    file.rewind().await?;
    let mut left = len;
    let mut buffer = vec![0_u8; TRANSFER_CHUNK_LEN];
    while left > 0 {
        let want = usize::try_from(left)
            .unwrap_or(usize::MAX)
            .min(buffer.len());
        let slice = buffer.get_mut(..want).unwrap_or_default();
        let read = file.read(slice).await?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        hash.update(slice.get(..read).unwrap_or_default());
        left = left.saturating_sub(u64::try_from(read).unwrap_or(u64::MAX));
    }
    Ok(())
}

async fn read_up_to(file: &mut tokio::fs::File, buffer: &mut [u8]) -> usize {
    let mut filled = 0;
    while filled < buffer.len() {
        let Some(rest) = buffer.get_mut(filled..) else {
            break;
        };
        match file.read(rest).await {
            Ok(0) | Err(_) => break,
            Ok(read) => filled += read,
        }
    }
    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_types_are_sniffed_from_the_first_bytes() {
        assert_eq!(sniff_media_type(b"\x89PNG\r\n\x1a\n\0\0"), "image/png");
        assert_eq!(sniff_media_type(b"\xff\xd8\xff\xe0"), "image/jpeg");
        assert_eq!(sniff_media_type(b"RIFF\0\0\0\0WEBPVP8 "), "image/webp");
        assert_eq!(sniff_media_type(b"\0\0\0\x18ftypmp42"), "video/mp4");
        assert_eq!(sniff_media_type(b"hello"), "application/octet-stream");
        assert_eq!(sniff_media_type(b""), "application/octet-stream");
    }

    #[test]
    fn file_names_are_ids_only() {
        let root = std::env::temp_dir().join(format!("parties-files-{}", std::process::id()));
        let store =
            FileStore::open(&root.join("files"), &root.join("tmp")).expect("a temporary directory");
        let id = AttachmentId(0x0123_4567_89ab_cdef);
        assert!(
            store
                .path(id)
                .ends_with(Path::new("ef").join("0123456789abcdef"))
        );
        assert!(
            store
                .part_path(id)
                .ends_with(Path::new("tmp").join("0123456789abcdef.part"))
        );
        store.remove(id);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn hashing_a_prefix_matches_hashing_the_bytes() {
        let root = std::env::temp_dir().join(format!("parties-hash-{}", std::process::id()));
        std::fs::create_dir_all(&root).expect("a temporary directory");
        let path = root.join("part");
        let bytes: Vec<u8> = (0..200_000_u32).map(|n| (n % 251) as u8).collect();
        std::fs::write(&path, &bytes).expect("written");
        let mut file = tokio::fs::File::open(&path).await.expect("opened");
        let mut hash = Sha512::new();
        hash_prefix(&mut file, 150_000, &mut hash)
            .await
            .expect("hashed");
        let mut direct = Sha512::new();
        direct.update(&bytes[..150_000]);
        assert_eq!(hash.finalize(), direct.finalize());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_transfer_frame_bound_holds_for_headers() {
        let mut buffer = BytesMut::new();
        buffer.extend_from_slice(&[0x80, 0x01, 0x00, 0x00]);
        assert!(peek_frame(&buffer, MAX_TRANSFER_FRAME_LEN).is_err());
    }
}
