//! Chat messages for those who see their channel.

use parties_perm::UserId;
use parties_proto::bytes::Bytes;
use parties_proto::ids::SessionId;
use parties_proto::v2::{self, event::Body};

use super::super::World;
use crate::storage::{Mentions, StoredAttachment, StoredMessage, StoredReaction, SystemNotice};

/// A file of a message on the wire.
pub(in crate::world) fn wire_attachment(attachment: &StoredAttachment) -> v2::Attachment {
    v2::Attachment {
        id: attachment.id.0,
        name: attachment.name.clone(),
        size: attachment.size,
        media_type: attachment.media_type.clone(),
        sha512: Bytes::copy_from_slice(&attachment.sha512),
        width: attachment.width,
        height: attachment.height,
    }
}

/// Who a message notifies, on the wire.
pub(in crate::world) fn wire_mentions(mentions: &Mentions) -> v2::Mentions {
    v2::Mentions {
        user_ids: mentions.users.iter().map(|user| user.0).collect(),
        role_ids: mentions.roles.iter().map(|role| role.0).collect(),
        everyone: mentions.everyone,
    }
}

fn wire_reaction(reaction: &StoredReaction) -> v2::Reaction {
    v2::Reaction {
        emoji: reaction.emoji.clone(),
        count: reaction.count,
        me: reaction.me,
    }
}

impl World {
    /// A chat message on the wire. Private: a message leaves this module
    /// only through a function that has checked the receiver's view.
    /// `history` is whether the receiver may read the channel's history:
    /// the quote of a reply is a piece of it, and without the permission
    /// the message is shown as if it answered nothing.
    fn wire_message(&self, message: &StoredMessage, history: bool) -> v2::Message {
        v2::Message {
            id: message.id.0,
            channel_id: message.channel.0,
            author_id: message.author.map_or(0, |author| author.0),
            text: message.text.clone(),
            reply_to: message.reply_to.as_ref().filter(|_| history).map(|reply| {
                v2::ReplyReference {
                    message_id: reply.message.0,
                    author_id: reply.author.map_or(0, |author| author.0),
                    excerpt: reply.excerpt.clone(),
                    deleted: reply.deleted,
                    has_attachments: reply.has_attachments,
                    plugin_id: self.plugin_id_of(reply.author),
                }
            }),
            attachments: message.attachments.iter().map(wire_attachment).collect(),
            reactions: message.reactions.iter().map(wire_reaction).collect(),
            mentions: Some(wire_mentions(&message.mentions)),
            edited_at_ms: message.edited_at.map_or(0, |edited| edited.0),
            pinned: message.pinned,
            plugin_id: self.plugin_id_of(message.author),
            system: message.system.map(|notice| v2::SystemNotice {
                kind: Some(match notice {
                    SystemNotice::MemberJoined { user, code_creator } => {
                        v2::system_notice::Kind::MemberJoined(v2::MemberJoinedNotice {
                            user_id: user.0,
                            join_code_creator_id: code_creator.map_or(0, |creator| creator.0),
                        })
                    }
                }),
            }),
        }
    }

    /// The id of the plugin that is this author, also of one that was removed;
    /// empty for a member and for the server.
    fn plugin_id_of(&self, author: Option<UserId>) -> String {
        let plugin = self.plugin_of(author);
        plugin.map_or_else(String::new, |author| author.plugin.to_string())
    }

    /// A message for the response to `session`; nothing when the session
    /// does not see the message's channel.
    pub(in crate::world) fn message_for(
        &self,
        session: SessionId,
        message: &StoredMessage,
    ) -> Option<v2::Message> {
        let view = &self.sessions.get(&session)?.view;
        view.sees(message.channel)
            .then(|| self.wire_message(message, view.reads_history(message.channel)))
    }

    /// Messages for a page sent to `session`: the ones in channels the
    /// session sees.
    pub(in crate::world) fn messages_for(
        &self,
        session: SessionId,
        messages: &[StoredMessage],
    ) -> Vec<v2::Message> {
        messages
            .iter()
            .filter_map(|message| self.message_for(session, message))
            .collect()
    }

    /// A message was posted. It has no reactions yet, so it is the same
    /// for every receiver, but for the quote of a reply: that is for those
    /// who may read the channel's history.
    pub(in crate::world) fn emit_message_created(&mut self, message: &StoredMessage) {
        let (readers, others): (Vec<_>, Vec<_>) = self
            .seeing(message.channel)
            .into_iter()
            .partition(|session| {
                message.reply_to.is_none()
                    || self
                        .sessions
                        .get(session)
                        .is_some_and(|session| session.view.reads_history(message.channel))
            });
        for (recipients, history) in [(readers, true), (others, false)] {
            let message = self.wire_message(message, history);
            let former_members = self.former_in_messages(core::slice::from_ref(&message));
            let message = Some(message);
            let body = Body::MessageCreated(v2::MessageCreated {
                message,
                former_members,
            });
            self.outbox.push(body, recipients);
        }
    }
}
