//! What the window reads of the plugins of a session, and of what they run.

use std::collections::BTreeMap;
use std::sync::Arc;

use parties_core::{PluginFace, Plugins, Table};
use parties_proto::v2;

/// The plugins of a party, as every member sees them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PluginsHere {
    /// The server has plugins.
    pub offered: bool,
    /// Those that run, by id. Another map says that one began, ended or
    /// changed.
    pub running: Arc<BTreeMap<String, Arc<v2::Plugin>>>,
    /// The faces that are here, by the plugin.
    pub faces: Arc<BTreeMap<String, Arc<PluginFace>>>,
    /// What they run in the channels the user sees, by id: in the order it was
    /// started.
    pub activities: Table<u64, v2::Activity>,
}

impl PluginsHere {
    pub fn of(plugins: &Plugins) -> Self {
        Self {
            offered: plugins.offered,
            running: Arc::clone(&plugins.running),
            faces: Arc::clone(&plugins.faces),
            activities: plugins.activities.clone(),
        }
    }
}
