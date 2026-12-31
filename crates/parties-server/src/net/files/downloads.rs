//! Download streams (`0x03`): an attachment, or a part of a plugin
//! (`docs/architecture/03-protocol-v2.md` section 7,
//! `docs/architecture/21-plugins.md` section 7).
//!
//! The world says whether the member may have the file; from then on it does
//! not matter what it is. A file that was opened is sent to its end, whatever
//! becomes of its message or of its plugin.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use parties_proto::bytes::Bytes;
use parties_proto::codes::StreamResetCode;
use parties_proto::frame::FrameCodec;
use parties_proto::ids::SessionId;
use parties_proto::limits::{CONTENT_HASH_LEN, TRANSFER_CHUNK_LEN};
use parties_proto::transfer::{self, TransferProgress};
use parties_proto::v2;
use parties_transport::{FrameWriter, SendStream};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use super::{Transfer, answer, ask, say};
use crate::net::Shared;
use crate::net::command::{Command, refused};
use crate::net::limits::TRANSFER_IDLE_TIMEOUT;

/// A file that a member may have.
#[derive(Debug)]
pub(crate) struct FileToSend {
    pub path: PathBuf,
    pub size: u64,
    pub sha512: [u8; CONTENT_HASH_LEN],
}

/// The same once it is open, at the place it is sent from.
struct OpenFile {
    file: File,
    about: FileToSend,
    progress: TransferProgress,
}

impl Transfer {
    /// A download stream.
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
        let mut writer = FrameWriter::<v2::DownloadReply>::new(send, FrameCodec::TRANSFER);
        let mut open = match find(&shared, session, &header).await {
            Some(Ok(open)) => open,
            Some(Err(status)) => {
                let refusals = &shared.counters.transfers_refused;
                refusals.fetch_add(1, Ordering::Relaxed);
                let reply = v2::DownloadReply {
                    kind: Some(v2::download_reply::Kind::Refused(status)),
                };
                return answer(&mut writer, &mut recv, &reply, StreamResetCode::NotAllowed).await;
            }
            None => return,
        };
        let accepted = v2::DownloadReply {
            kind: Some(v2::download_reply::Kind::Accepted(v2::DownloadAccepted {
                size: open.about.size,
                offset: header.offset,
                sha512: Bytes::copy_from_slice(&open.about.sha512),
            })),
        };
        if !say(&mut writer, &accepted).await {
            return;
        }
        let stream = writer.stream_mut();
        if send_rest(&mut open, stream).await.is_none() {
            return stream.reset(StreamResetCode::Cancelled);
        }
        if stream.finish().is_ok() {
            let _ = tokio::time::timeout(TRANSFER_IDLE_TIMEOUT, stream.acknowledged()).await;
        }
        recv.stop(StreamResetCode::Cancelled);
    }
}

/// The file a header names, or why it is not sent. `None`: the server ends.
async fn find(
    shared: &Shared,
    session: SessionId,
    header: &v2::DownloadHeader,
) -> Option<Result<OpenFile, v2::Status>> {
    let wanted = match transfer::downloaded(header) {
        Ok(wanted) => wanted,
        Err(error) => return Some(Err(refused(error.status_code(), &error.to_string()))),
    };
    let may = || {
        let wanted = wanted.clone();
        ask(shared, move |reply| Command::Download {
            session,
            wanted,
            reply,
        })
    };
    let (about, opened) = match open_allowed(may).await? {
        Ok(found) => found,
        Err(status) => return Some(Err(status)),
    };
    let Ok(progress) = TransferProgress::new(about.size, header.offset) else {
        let status = refused(v2::StatusCode::Invalid, "the offset is beyond the end");
        return Some(Err(status));
    };
    let at_offset = async {
        let mut file = opened?;
        file.seek(io::SeekFrom::Start(header.offset)).await?;
        io::Result::Ok(file)
    };
    Some(match at_offset.await {
        Ok(file) => Ok(OpenFile {
            file,
            about,
            progress,
        }),
        Err(error) => {
            tracing::error!(file = ?about.path.file_name(), %error, "a file cannot be sent");
            Err(refused(
                v2::StatusCode::Internal,
                "the server cannot read it",
            ))
        }
    })
}

/// Opens the file the world allows.
///
/// Files go after the world has forgotten them. So for one that is not there
/// the world is asked once more, and knows by then.
async fn open_allowed<A>(
    may: impl Fn() -> A,
) -> Option<Result<(FileToSend, io::Result<File>), v2::Status>>
where
    A: Future<Output = Option<Result<FileToSend, v2::Status>>>,
{
    let mut asked_again = false;
    loop {
        let about = match may().await? {
            Ok(about) => about,
            Err(status) => return Some(Err(status)),
        };
        match File::open(&about.path).await {
            Err(error) if error.kind() == io::ErrorKind::NotFound && !asked_again => {
                asked_again = true;
            }
            opened => return Some(Ok((about, opened))),
        }
    }
}

/// Writes what is left of a file, one chunk at a time. `None` when it did not
/// come to its end.
async fn send_rest(open: &mut OpenFile, stream: &mut SendStream) -> Option<()> {
    let mut buffer = vec![0_u8; TRANSFER_CHUNK_LEN];
    while !open.progress.is_complete() {
        let room = buffer.get_mut(..open.progress.next_chunk_len())?;
        let read = open.file.read(room).await.unwrap_or(0);
        if read == 0 {
            tracing::error!(file = ?open.about.path.file_name(), "a file is shorter than its record");
            return None;
        }
        let chunk = Bytes::copy_from_slice(room.get(..read)?);
        let written = tokio::time::timeout(TRANSFER_IDLE_TIMEOUT, stream.write_chunk(chunk)).await;
        written.ok()?.ok()?;
        open.progress.advance(read).ok()?;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// What the world says when it is asked, one after the other, and what
    /// becomes of the file then. All of it has to be asked for.
    async fn opened(answers: Vec<Result<&str, v2::StatusCode>>) -> Result<String, v2::StatusCode> {
        let folder = std::env::temp_dir().join(format!("parties-open-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        std::fs::write(folder.join("there"), b"file").expect("written");
        let answers = RefCell::new(answers.into_iter());
        let may = async || {
            let answer = answers.borrow_mut().next().expect("asked too often");
            let file = answer.map(|name| FileToSend {
                path: folder.join(name),
                size: 4,
                sha512: [0; CONTENT_HASH_LEN],
            });
            Some(file.map_err(|code| refused(code, "")))
        };
        let found = open_allowed(may).await.expect("the world is there");
        assert!(answers.borrow_mut().next().is_none(), "asked too seldom");
        let _ = std::fs::remove_dir_all(&folder);
        let (about, opened) = found.map_err(|status| status.code())?;
        let name = about.path.file_name().expect("a name").to_string_lossy();
        Ok(format!("{name}: {}", opened.is_ok()))
    }

    #[tokio::test]
    async fn the_world_is_asked_once_more_about_a_file_that_went() {
        let not_found = v2::StatusCode::NotFound;
        assert_eq!(opened(vec![Ok("there")]).await, Ok("there: true".into()));
        assert_eq!(opened(vec![Err(not_found)]).await, Err(not_found));
        // It went between the answer and here, and the world knows by now.
        assert_eq!(
            opened(vec![Ok("gone"), Err(not_found)]).await,
            Err(not_found)
        );
        assert_eq!(
            opened(vec![Ok("gone"), Ok("there")]).await,
            Ok("there: true".into())
        );
        // One that is lost is said to be, and not asked for for ever.
        assert_eq!(
            opened(vec![Ok("gone"), Ok("gone")]).await,
            Ok("gone: false".into())
        );
    }
}
