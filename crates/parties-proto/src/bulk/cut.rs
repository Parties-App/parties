//! What a client keeps of the lists within an entry.
//!
//! A frame bounds what an entry costs on the wire and not what it costs in
//! memory: an attachment of nothing takes two bytes there and more than a
//! hundred here. So the lists of an entry are cut when its frame comes, and
//! never more than one frame is held as it was sent.

use bytes::Bytes;

use crate::limits::{
    MAX_ATTACHMENTS_PER_MESSAGE, MAX_AUDIT_CHANGES, MAX_JOIN_CODE_USES, MAX_MENTIONS_PER_MESSAGE,
    MAX_REACTIONS_PER_MESSAGE, MAX_READY_ITEMS,
};
use crate::v2::{
    AuditEntry, Ban, JoinCode, Member, Mentions, Message, PicturePart, PluginEntry, Report,
};

/// How many roles an entry names at most: more than there can be, for all of
/// a server are in its snapshot.
const MAX_ROLES: usize = MAX_READY_ITEMS;

/// An entry of a page.
pub(super) trait Cut {
    /// Cuts the lists of the entry to one more than they may have. The one
    /// beyond the limit stays, so that whoever reads the entry sees that it
    /// breaks the rule.
    fn cut(&mut self);
}

/// Leaves `most` of a list and one more, and gives back the room of the rest.
fn cut<T>(list: &mut Vec<T>, most: usize) {
    list.truncate(most + 1);
    list.shrink_to_fit();
}

fn cut_mentions(mentions: Option<&mut Mentions>) {
    if let Some(mentions) = mentions {
        cut(&mut mentions.user_ids, MAX_MENTIONS_PER_MESSAGE);
        cut(&mut mentions.role_ids, MAX_MENTIONS_PER_MESSAGE);
    }
}

impl Cut for Message {
    fn cut(&mut self) {
        cut(&mut self.attachments, MAX_ATTACHMENTS_PER_MESSAGE);
        cut(&mut self.reactions, MAX_REACTIONS_PER_MESSAGE);
        cut_mentions(self.mentions.as_mut());
    }
}

impl Cut for Member {
    fn cut(&mut self) {
        cut(&mut self.role_ids, MAX_ROLES);
    }
}

impl Cut for JoinCode {
    fn cut(&mut self) {
        cut(&mut self.role_ids, MAX_ROLES);
        cut(&mut self.redeemed_by, MAX_JOIN_CODE_USES as usize);
    }
}

impl Cut for AuditEntry {
    fn cut(&mut self) {
        cut(&mut self.changes, MAX_AUDIT_CHANGES);
    }
}

impl Cut for Report {
    fn cut(&mut self) {
        if let Some(message) = &mut self.message {
            cut(&mut message.attachment_names, MAX_ATTACHMENTS_PER_MESSAGE);
            cut_mentions(message.mentions.as_mut());
        }
    }
}

/// It has no list.
impl Cut for Ban {
    fn cut(&mut self) {}
}

/// It has no list.
impl Cut for PicturePart {
    fn cut(&mut self) {}
}

/// A part of the preview of a track.
impl Cut for Bytes {
    fn cut(&mut self) {}
}

/// A plugin that breaks a rule is listed by its id: see
/// [`ListReader`](crate::plugins::ListReader), which reads these.
impl Cut for PluginEntry {
    fn cut(&mut self) {}
}
