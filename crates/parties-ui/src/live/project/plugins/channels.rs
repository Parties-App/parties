//! Where a plugin works: the channels of the party, by the names the user
//! knows them by.

use std::collections::BTreeSet;

use parties_proto::v2::{self, ChannelKind, PluginInfo};

use super::super::super::source::PartyData;
use crate::l10n::{list, row};
use crate::model::{AdminChannel, ChannelId, PluginChannel, RoomId};
use crate::msg;

/// How many channels are named one by one.
const NAMED: usize = 3;

/// The kinds of channels there are for people, voice first, as in the list of
/// the party.
const KINDS: [ChannelKind; 2] = [ChannelKind::Voice, ChannelKind::Text];

/// The id a channel has in the party.
pub(in crate::live) const fn channel_id(channel: AdminChannel) -> u64 {
    match channel {
        AdminChannel::Voice(RoomId(id)) | AdminChannel::Text(ChannelId(id)) => id,
    }
}

/// The channels the user sees, in the order of the list of the party.
fn seen(data: &PartyData) -> impl Iterator<Item = (AdminChannel, &v2::Channel)> {
    KINDS.into_iter().flat_map(|kind| {
        data.channels_of(kind).into_iter().map(move |channel| {
            let id = match kind {
                ChannelKind::Text => AdminChannel::Text(ChannelId(channel.id)),
                _ => AdminChannel::Voice(RoomId(channel.id)),
            };
            (id, channel)
        })
    })
}

/// The channels a plugin can work in, and in which it does. One it works in
/// is there whatever its kind, so that it can be turned off, and so is one of
/// those that are `shown`: it can be turned on again. A plugin that says no
/// kind works in voice channels, where activities are.
pub(super) fn offered(
    data: &PartyData,
    info: &PluginInfo,
    on: &BTreeSet<u64>,
    shown: &[PluginChannel],
) -> Vec<PluginChannel> {
    let kinds: Vec<ChannelKind> = info.channel_kinds().collect();
    let works_in = |channel: AdminChannel| match channel {
        AdminChannel::Voice(_) => kinds.is_empty() || kinds.contains(&ChannelKind::Voice),
        AdminChannel::Text(_) => kinds.contains(&ChannelKind::Text),
    };
    let is_shown = |channel: AdminChannel| shown.iter().any(|row| row.channel == channel);
    seen(data)
        .map(|(id, channel)| PluginChannel {
            channel: id,
            name: channel.name.clone(),
            on: on.contains(&channel.id),
        })
        .filter(|row| row.on || works_in(row.channel) || is_shown(row.channel))
        .collect()
}

/// "Lounge, Late night and Quiet focus": the first of them when there are
/// more than [`NAMED`], and that there are others the user does not see.
pub(super) fn named(data: &PartyData, on: &BTreeSet<u64>, elsewhere: bool) -> String {
    let names: Vec<String> = seen(data)
        .filter(|(_, channel)| on.contains(&channel.id))
        .map(|(_, channel)| channel.name.clone())
        .collect();
    let named = match names.as_slice() {
        [] if elsewhere => return msg::plugins_channels_only_elsewhere().to_owned(),
        [] => return msg::plugins_channels_none().to_owned(),
        [first, second, rest @ ..] if names.len() > NAMED => {
            let first = row(&[first.clone(), second.clone()]);
            msg::plugins_channels_more(&first, rest.len())
        }
        all => list(all),
    };
    if elsewhere {
        msg::plugins_channels_elsewhere(&named)
    } else {
        named
    }
}
