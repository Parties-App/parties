//! How a caller asks a session for a part of a plugin.

use tokio::sync::oneshot;

use super::super::{Command, SessionHandle};
use crate::parts::{
    PartError, PartKind, PartRequest, PartTicket, PluginAssets, PluginCode, Unpacked,
};

/// Who wants a part, which says what becomes of one that did not come a moment
/// ago.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asker {
    /// The client by itself. It is told what went wrong until the part may be
    /// asked for again.
    Client,
    /// A person pressed something for it: that is a new try, unless it can
    /// never succeed. Only a client that runs pages has somebody open one.
    #[cfg(feature = "run-plugins")]
    Person,
}

/// A caller asks for a part.
pub(crate) struct PartAsk {
    pub(super) plugin: String,
    pub(super) kind: PartKind,
    pub(super) by: Asker,
    pub(super) reply: oneshot::Sender<Result<PartTicket, PartError>>,
}

impl SessionHandle {
    /// The pictures and sounds of a plugin that runs, for whoever opens a page
    /// of it. They are looked for in the cache and fetched if they are not
    /// there; [`PartRequest::ready`] waits for them.
    ///
    /// They stay in memory for as long as a caller has them, or the request
    /// they came with.
    ///
    /// # Errors
    ///
    /// [`PartError`], if it is known at once that they will not come.
    pub async fn plugin_assets(
        &self,
        plugin: &str,
    ) -> Result<PartRequest<PluginAssets>, PartError> {
        self.plugin_assets_for(plugin, Asker::Client).await
    }

    /// The program of the pages of a plugin that runs, otherwise as
    /// [`Self::plugin_assets`].
    ///
    /// # Errors
    ///
    /// [`PartError`], if it is known at once that it will not come.
    pub async fn plugin_code(&self, plugin: &str) -> Result<PartRequest<PluginCode>, PartError> {
        self.plugin_code_for(plugin, Asker::Client).await
    }

    pub(crate) async fn plugin_assets_for(
        &self,
        plugin: &str,
        by: Asker,
    ) -> Result<PartRequest<PluginAssets>, PartError> {
        let ticket = self.ask_for_part(plugin, PartKind::Assets, by).await?;
        Ok(PartRequest::new(ticket, |part| match part {
            Unpacked::Assets(assets) => Some(assets),
            _ => None,
        }))
    }

    pub(crate) async fn plugin_code_for(
        &self,
        plugin: &str,
        by: Asker,
    ) -> Result<PartRequest<PluginCode>, PartError> {
        let ticket = self.ask_for_part(plugin, PartKind::Code, by).await?;
        Ok(PartRequest::new(ticket, |part| match part {
            Unpacked::Code(code) => Some(code),
            _ => None,
        }))
    }

    async fn ask_for_part(
        &self,
        plugin: &str,
        kind: PartKind,
        by: Asker,
    ) -> Result<PartTicket, PartError> {
        let plugin = plugin.to_owned();
        let (reply, answer) = oneshot::channel();
        let ask = Command::Part(PartAsk {
            plugin,
            kind,
            by,
            reply,
        });
        let sent = self.commands.send(ask).await;
        sent.map_err(|_| PartError::Ended)?;
        answer.await.map_err(|_| PartError::Ended)?
    }
}
