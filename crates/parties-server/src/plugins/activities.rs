//! What the server keeps of the activities of plugins.

use parties_perm::{ChannelId, UserId};
use parties_plugin_api::manifest::{self, PluginId};

use crate::ids::ActivityId;
use crate::model::ChannelKind;

/// An activity as the database has it. Its status line is not in it: the next
/// run of the plugin sets it anew.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptActivity {
    /// Its number, which says when it began.
    pub id: ActivityId,
    /// Whose it is.
    pub plugin: PluginId,
    /// Where it runs.
    pub channel: ChannelId,
    /// Who started it. They may be no member any more.
    pub started_by: UserId,
}

/// Where activities of a plugin run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ActivityRules {
    channels: Vec<manifest::ChannelKind>,
    per_channel: usize,
}

impl From<&manifest::Activity> for ActivityRules {
    fn from(activity: &manifest::Activity) -> Self {
        Self {
            channels: activity.channels.clone(),
            per_channel: usize::try_from(activity.per_channel).unwrap_or(usize::MAX),
        }
    }
}

impl ActivityRules {
    /// How many can run at a time in a channel of this kind.
    pub(super) fn most_in(&self, kind: ChannelKind) -> usize {
        let kind = match kind {
            ChannelKind::Voice => manifest::ChannelKind::Voice,
            ChannelKind::Text => manifest::ChannelKind::Text,
            ChannelKind::Category => return 0,
        };
        if self.channels.contains(&kind) {
            self.per_channel
        } else {
            0
        }
    }
}
