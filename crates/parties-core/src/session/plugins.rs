//! Installing a plugin on the server of a session
//! (`docs/architecture/21-plugins.md` section 8): the package is announced,
//! and then sent on an upload stream.

mod adding;
mod included;
mod listed;

use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use parties_proto::bytes::Bytes;
use parties_proto::codes::StreamResetCode;
use parties_proto::v2;
use tokio::sync::oneshot;

pub(super) use self::listed::{PluginLists, changes_the_list};
use super::task::SessionTask;
use super::transfers::WorkerOutput;
use super::wire::Live;
use super::{Command, SessionHandle};
use crate::error::RequestError;
use crate::transfer::worker::{self, Hashed, StreamFailure, Token};
use crate::transfer::{TransferError, UploadSource};

/// The package of a plugin on its way to the server.
pub(crate) struct PluginPackage {
    package: UploadSource,
    announced: Hashed,
    token: Token,
    /// How many bytes of it went.
    sent: Arc<AtomicU64>,
    reply: oneshot::Sender<Result<v2::UploadCompleted, StreamFailure>>,
}

impl SessionHandle {
    /// Installs the plugin in this package, or updates it: a request of the
    /// owner. Returns the id of the plugin once the server has checked the
    /// package and keeps it.
    ///
    /// Dropping the call ends the sending, and the server throws away what it
    /// has of the package. A package it had whole by then may still be
    /// installed.
    ///
    /// # Errors
    ///
    /// [`TransferError::Refused`] with what the server said, of the request
    /// or of the package. After [`TransferError::Disconnected`] it is not
    /// known whether the plugin is installed: the list of plugins says.
    pub async fn install_plugin(&self, package: Bytes) -> Result<String, TransferError> {
        let package = UploadSource::Bytes(package);
        let announced = worker::hash_source(package.clone(), Arc::default()).await?;
        let token = self.announce_plugin(announced).await.map_err(refused)?;
        self.send_package(package, announced, token, Arc::default())
            .await
    }

    /// Tells the server that a package comes, and gives the token to send it
    /// with.
    async fn announce_plugin(&self, announced: Hashed) -> Result<Token, RequestError> {
        let request = v2::InstallPlugin {
            size: announced.size,
            sha512: Bytes::copy_from_slice(&announced.sha512),
        };
        let accepted = self.request(request).await?;
        let token = Token::try_from(accepted.upload_token.as_ref());
        token.map_err(|_| RequestError::MalformedResponse)
    }

    /// Sends the package that was announced, and gives the id of the plugin.
    async fn send_package(
        &self,
        package: UploadSource,
        announced: Hashed,
        token: Token,
        sent: Arc<AtomicU64>,
    ) -> Result<String, TransferError> {
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(Command::PluginPackage(PluginPackage {
                package,
                announced,
                token,
                sent,
                reply,
            }))
            .await
            .map_err(|_| TransferError::Disconnected)?;
        let answer = answer.await;
        self.plugins_changed();
        match answer {
            Ok(Ok(sent)) if sent.plugin_id.is_empty() => Err(TransferError::Malformed),
            Ok(Ok(sent)) => Ok(sent.plugin_id),
            // So the server ends a package that broke off on its side of a
            // connection that is going.
            Ok(Err(StreamFailure::Failed(TransferError::Reset {
                code: Some(StreamResetCode::Cancelled),
            })))
            | Ok(Err(StreamFailure::Lost))
            | Err(_) => Err(TransferError::Disconnected),
            Ok(Err(StreamFailure::Failed(error))) => Err(error),
        }
    }
}

fn refused(error: RequestError) -> TransferError {
    match error {
        RequestError::MalformedResponse => TransferError::Malformed,
        RequestError::Disconnected | RequestError::NotConnected | RequestError::NoSuchSession => {
            TransferError::Disconnected
        }
        other => TransferError::Refused(other),
    }
}

impl SessionTask {
    /// Sends a package. Without a connection nobody waits for it at the
    /// server any more.
    pub(super) fn send_plugin(&mut self, live: Option<&Live>, sent: PluginPackage) {
        let PluginPackage {
            package,
            announced,
            token,
            sent: progress,
            mut reply,
        } = sent;
        let Some(live) = live else {
            let _ = reply.send(Err(StreamFailure::Lost));
            return;
        };
        let connection = live.connection.clone();
        self.transfers.workers.spawn(async move {
            let sending =
                worker::upload_whole(connection, package, token, false, announced, progress);
            tokio::select! {
                sent = sending => {
                    let _ = reply.send(sent);
                }
                // Nobody waits for the answer any more.
                () = reply.closed() => {}
            }
            WorkerOutput::Quiet
        });
    }
}
