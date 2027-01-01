//! What the window reads of the plugins of a session, but for their faces.

use std::collections::BTreeMap;
use std::sync::Arc;

use parties_core::Plugins;
use parties_proto::v2;

/// The plugins of a party, as every member sees them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PluginsHere {
    /// The server has plugins.
    pub offered: bool,
    /// Those that run, by id. Another map says that one began, ended or
    /// changed.
    pub running: Arc<BTreeMap<String, Arc<v2::Plugin>>>,
}

impl PluginsHere {
    pub fn of(plugins: &Plugins) -> Self {
        Self {
            offered: plugins.offered,
            running: Arc::clone(&plugins.running),
        }
    }
}
