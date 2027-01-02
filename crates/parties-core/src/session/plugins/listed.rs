//! The list of the plugins, for whoever shows it and changes something in it.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use parties_proto::plugins::listed;
use parties_proto::v2::{self, client_frame::Body};
use tokio::sync::Mutex;

use super::super::SessionHandle;
use crate::error::RequestError;
use crate::plugins::PluginList;

/// The lists of a session, one after the other, shared by its handles.
#[derive(Clone, Debug, Default)]
pub(crate) struct PluginLists(Arc<Lists>);

#[derive(Debug, Default)]
struct Lists {
    /// The number of the last list. Whoever has this asks.
    last: Mutex<u64>,
    /// How many changes were answered.
    changes: AtomicU64,
}

impl PluginLists {
    /// A request that changes something in the list was answered, in whatever
    /// way. Said before anybody else hears the answer.
    fn changed(&self) {
        self.0.changes.fetch_add(1, Ordering::AcqRel);
    }

    fn changes(&self) -> u64 {
        self.0.changes.load(Ordering::Acquire)
    }
}

/// Whether a request changes something of what the list says.
pub(crate) const fn changes_the_list(body: &Body) -> bool {
    matches!(
        body,
        Body::InstallPlugin(_)
            | Body::InstallIncludedPlugin(_)
            | Body::ApprovePlugin(_)
            | Body::ConfigurePlugin(_)
            | Body::SetPluginChannels(_)
            | Body::EnablePlugin(_)
            | Body::RemovePlugin(_)
    )
}

impl SessionHandle {
    /// The plugins of the party, with what they say in this language (a tag
    /// such as `pt-BR`), or in English where a plugin does not have it.
    ///
    /// One list is asked for at a time, and one that was on its way while this
    /// session changed something is asked for once more. So nobody who heard
    /// that their change was taken gets a list from before it.
    ///
    /// # Errors
    ///
    /// As [`SessionHandle::fetch`]. [`RequestError::Unsupported`]: the server
    /// has no plugins.
    pub async fn list_plugins(&self, language: &str) -> Result<PluginList, RequestError> {
        let mut last = self.plugin_lists.0.last.lock().await;
        loop {
            let before = self.plugin_lists.changes();
            let list = v2::ListPlugins {
                language: language.to_owned(),
            };
            let page = self.fetch(list).await?;
            // Every turn but the first is for a change of this session.
            if self.plugin_lists.changes() != before {
                continue;
            }
            *last += 1;
            let listing = listed(page).map_err(|_| RequestError::MalformedResponse)?;
            return Ok(PluginList {
                plugins: listing.plugins,
                included: listing.included,
                is_reading_included: listing.is_reading_included,
                number: *last,
            });
        }
    }

    /// See [`PluginLists::changed`].
    pub(in crate::session) fn plugins_changed(&self) {
        self.plugin_lists.changed();
    }
}
