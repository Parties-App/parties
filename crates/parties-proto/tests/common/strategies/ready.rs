//! The strategy for the snapshot a session starts with.

use bytes::Bytes;
use parties_proto::v2::{ReadState, Ready};
use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;

use super::{
    activity, channel, channel_permissions, id, mask, member, plugin, role, role_limits,
    server_settings, track, voice_state,
};

/// A snapshot in one piece: `more` is not set.
pub fn ready() -> BoxedStrategy<Ready> {
    (
        (
            id(),
            option::of(server_settings()),
            id(),
            id(),
            option::of(member()),
        ),
        (
            vec(role(), 0..5),
            vec(channel(), 0..6),
            mask(),
            vec(channel_permissions(), 0..6),
            option::of(role_limits()),
        ),
        (
            vec(voice_state(), 0..6),
            vec(track(), 0..6),
            vec(member(), 0..12),
        ),
        (
            any::<bool>(),
            any::<u32>(),
            vec(read_state(), 0..6),
            // A key, or none.
            prop_oneof![
                Just(Bytes::new()),
                vec(any::<u8>(), 32).prop_map(Bytes::from)
            ],
            any::<u32>(),
            (vec(plugin(), 0..3), vec(activity(), 0..3), any::<u64>()),
        ),
    )
        .prop_map(
            |(
                (seq, settings, owner_id, everyone_role_id, me),
                (roles, channels, server_permissions, channel_permissions, limits),
                (voice_states, tracks, members),
                (
                    members_partial,
                    member_count,
                    read_states,
                    picture_cache_key,
                    open_reports,
                    (plugins, activities, party_time_ms),
                ),
            )| Ready {
                more: false,
                seq,
                settings,
                owner_id,
                everyone_role_id,
                me,
                roles,
                channels,
                server_permissions,
                channel_permissions,
                limits,
                voice_states,
                tracks,
                members,
                members_partial,
                member_count,
                read_states,
                picture_cache_key,
                open_reports,
                plugins,
                activities,
                party_time_ms,
            },
        )
        .boxed()
}

fn read_state() -> BoxedStrategy<ReadState> {
    (id(), id(), id(), any::<u32>())
        .prop_map(
            |(channel_id, last_read_id, last_message_id, mention_count)| ReadState {
                channel_id,
                last_read_id,
                last_message_id,
                mention_count,
            },
        )
        .boxed()
}
