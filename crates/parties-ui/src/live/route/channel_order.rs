//! Moving a channel up and down in the list of its kind.

use parties_proto::v2::{self, ChannelKind};

use super::super::effect::{Effect, PartyRequest, Then};
use super::super::source::Sources;
use super::super::view::ViewState;
use super::{ask, channel_row, front};
use crate::model::AdminChannel;
use crate::msg;

/// Swaps a channel with the one above or under it in the list of its
/// kind. At the end of the list nothing moves, and neither does a channel
/// across categories: one request orders the channels of one parent.
pub(super) fn move_channel(
    view: &ViewState,
    sources: &Sources,
    channel: AdminChannel,
    up: bool,
) -> Vec<Effect> {
    let Some((party, session)) = front(view, sources) else {
        return Vec::new();
    };
    let data = &session.data;
    let kind = match channel {
        AdminChannel::Voice(_) => ChannelKind::Voice,
        AdminChannel::Text(_) => ChannelKind::Text,
    };
    let Some(row) = channel_row(data, channel) else {
        return Vec::new();
    };
    let listed = data.channels_of(kind);
    let other = listed
        .iter()
        .position(|entry| entry.id == row.id)
        .and_then(|at| if up { at.checked_sub(1) } else { Some(at + 1) })
        .and_then(|to| listed.get(to));
    let Some(other) = other.filter(|other| other.parent_id == row.parent_id) else {
        return Vec::new();
    };
    // Every channel of the parent, in the order they have, with the two
    // in each other's place.
    let mut siblings: Vec<&v2::Channel> = data
        .channels
        .values()
        .filter(|entry| entry.parent_id == row.parent_id)
        .map(|entry| &**entry)
        .collect();
    siblings.sort_by_key(|entry| (entry.position, entry.id));
    let channel_ids = siblings
        .into_iter()
        .map(|entry| {
            if entry.id == row.id {
                other.id
            } else if entry.id == other.id {
                row.id
            } else {
                entry.id
            }
        })
        .collect();
    vec![ask(
        party,
        session,
        PartyRequest::ReorderChannels(v2::ReorderChannels {
            parent_id: row.parent_id,
            channel_ids,
        }),
        if kind == ChannelKind::Voice {
            msg::failed_move_room()
        } else {
            msg::failed_move_channel()
        },
        Then::Nothing,
    )]
}
