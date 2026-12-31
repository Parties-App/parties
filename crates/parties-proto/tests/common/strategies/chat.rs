//! Strategies for what a chat message holds.

use parties_proto::v2::{
    Attachment, MemberJoinedNotice, Mentions, Message, Reaction, ReplyReference, SystemNotice,
    system_notice,
};
use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;

use super::{blob, id, text};

pub(super) fn mentions() -> BoxedStrategy<Mentions> {
    (vec(id(), 0..4), vec(id(), 0..3), any::<bool>())
        .prop_map(|(user_ids, role_ids, everyone)| Mentions {
            user_ids,
            role_ids,
            everyone,
        })
        .boxed()
}

fn attachment() -> BoxedStrategy<Attachment> {
    (
        (id(), text(40), any::<u64>(), text(20)),
        (blob(64), any::<[u32; 2]>()),
    )
        .prop_map(
            |((id, name, size, media_type), (sha512, pixels))| Attachment {
                id,
                name,
                size,
                media_type,
                sha512,
                width: pixels[0],
                height: pixels[1],
            },
        )
        .boxed()
}

/// A chat message: any combination of what a message can hold.
pub fn message() -> BoxedStrategy<Message> {
    let reply = (id(), id(), text(100), any::<[bool; 2]>(), text(100)).prop_map(
        |(message_id, author_id, excerpt, flags, plugin_id)| ReplyReference {
            message_id,
            author_id,
            excerpt,
            deleted: flags[0],
            has_attachments: flags[1],
            plugin_id,
        },
    );
    let reaction = (text(4), any::<u32>(), any::<bool>()).prop_map(|(emoji, count, me)| Reaction {
        emoji,
        count,
        me,
    });
    let system = option::of((id(), id())).prop_map(|joined| SystemNotice {
        kind: joined.map(|(user_id, join_code_creator_id)| {
            system_notice::Kind::MemberJoined(MemberJoinedNotice {
                user_id,
                join_code_creator_id,
            })
        }),
    });
    (
        (id(), id(), id(), text(200), option::of(reply)),
        (
            vec(attachment(), 0..3),
            vec(reaction, 0..4),
            option::of(mentions()),
        ),
        (any::<u64>(), any::<bool>(), option::of(system), text(100)),
    )
        .prop_map(
            |(
                (id, channel_id, author_id, text, reply_to),
                (attachments, reactions, mentions),
                (edited_at_ms, pinned, system, plugin_id),
            )| Message {
                id,
                channel_id,
                author_id,
                text,
                reply_to,
                attachments,
                reactions,
                mentions,
                edited_at_ms,
                pinned,
                system,
                plugin_id,
            },
        )
        .boxed()
}
