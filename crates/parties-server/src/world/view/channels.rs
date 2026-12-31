//! Channels on the wire.

use parties_proto::v2;

use super::{SessionView, wire_overwrite};
use crate::model::{ChannelKind, ChannelState};
use crate::settings::caps_to_wire;

impl From<ChannelKind> for v2::ChannelKind {
    fn from(kind: ChannelKind) -> Self {
        match kind {
            ChannelKind::Category => Self::Category,
            ChannelKind::Voice => Self::Voice,
            ChannelKind::Text => Self::Text,
        }
    }
}

/// A channel as one receiver sees it. The category it is in is named only
/// to a receiver that sees the category.
pub(super) fn wire_channel(channel: &ChannelState, view: &SessionView) -> v2::Channel {
    v2::Channel {
        id: channel.id.0,
        revision: channel.revision,
        kind: v2::ChannelKind::from(channel.kind).into(),
        parent_id: view.reference(channel.parent),
        position: channel.position,
        name: channel.name.clone(),
        topic: channel.topic.clone(),
        overwrites: channel.overwrites.iter().map(wire_overwrite).collect(),
        user_limit: channel.user_limit,
        limit_caps: Some(caps_to_wire(&channel.limit_caps)),
        slow_mode_seconds: channel.slow_mode_seconds,
    }
}
