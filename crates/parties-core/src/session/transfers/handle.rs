//! The files of a session as its callers ask for them: a row for each, which
//! says how it goes.

use std::path::PathBuf;

use parties_proto::v2;
use tokio::sync::oneshot;

use super::{TransferCommand, TransferReply};
use crate::session::{Command, SessionHandle};
use crate::transfer::{NewUpload, TransferError, TransferId};

impl SessionHandle {
    /// Adds a file to the message being written in an open chat and starts
    /// to upload it. The upload is a row of
    /// [`SessionState::transfers`](crate::SessionState::transfers) and of the chat's draft
    /// ([`Chat::uploads`](crate::Chat::uploads)) when this returns; name
    /// it in [`NewMessage::attachments`](crate::NewMessage::attachments) to send it. An upload that no
    /// message is sent with is cancelled when its chat closes or the
    /// session ends.
    ///
    /// # Errors
    ///
    /// [`TransferError::NotOpen`], [`TransferError::TooMany`], or a name
    /// or media type that is not allowed. Everything that happens later
    /// (a file that cannot be read, a server that refuses the size) is
    /// the status of the row.
    pub async fn upload(
        &self,
        channel_id: u64,
        upload: NewUpload,
    ) -> Result<TransferId, TransferError> {
        self.ask_transfer(|reply| TransferCommand::Upload {
            channel_id,
            upload,
            reply,
        })
        .await
    }

    /// Fetches an attachment to `path`, which the caller chose: a user
    /// through a file dialog. The engine makes no path from the name an
    /// attachment has. The file is written next to `path` with `.part`
    /// appended and renamed once it is whole and has the hash of the
    /// attachment; a partial file from an earlier attempt is continued.
    ///
    /// The download is a row of [`SessionState::transfers`](crate::SessionState::transfers) when this
    /// returns.
    ///
    /// # Errors
    ///
    /// [`TransferError::BadAttachment`] or [`TransferError::TooMany`].
    pub async fn download(
        &self,
        attachment: &v2::Attachment,
        path: impl Into<PathBuf>,
    ) -> Result<TransferId, TransferError> {
        let attachment = attachment.clone();
        let path = path.into();
        self.ask_transfer(|reply| TransferCommand::Download {
            attachment,
            path,
            reply,
        })
        .await
    }

    /// Cancels a transfer, or removes the row of one that ended. The row
    /// is gone once nothing of the transfer is left: the server dropped
    /// the upload, the partial file of the download is deleted. Returns
    /// whether there was such a transfer.
    pub async fn cancel_transfer(&self, id: TransferId) -> bool {
        let (reply, answer) = oneshot::channel();
        let command = Command::Transfer(TransferCommand::Cancel { id, reply });
        self.commands.send(command).await.is_ok() && answer.await.unwrap_or(false)
    }

    async fn ask_transfer(
        &self,
        command: impl FnOnce(TransferReply) -> TransferCommand,
    ) -> Result<TransferId, TransferError> {
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(Command::Transfer(command(reply)))
            .await
            .map_err(|_| TransferError::Disconnected)?;
        answer.await.map_err(|_| TransferError::Disconnected)?
    }
}
