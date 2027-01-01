use parties_proto::v2;

use super::Typed;
use crate::model::{channel_name_kept, topic_kept};

/// What the user typed into the fields of the channel in the editor and did
/// not save. A field that was not touched shows what the party has, and is
/// not sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelDraft {
    pub name: Typed,
    pub topic: Typed,
}

impl ChannelDraft {
    /// The texts of the two fields, for a channel that the party has as
    /// `now`.
    pub fn fields(&self, now: &v2::Channel) -> (String, String) {
        let name = self.name.text().unwrap_or(&now.name);
        let topic = self.topic.text().unwrap_or(&now.topic);
        (name.to_owned(), topic.to_owned())
    }

    /// Lets go of what the party has by now. While a save is under way that is
    /// what was sent, and nothing that was typed since: what the party still
    /// has is another once the save is over.
    pub fn follow(&mut self, now: &v2::Channel, is_saving: bool) {
        if is_saving {
            self.name.look(&now.name, channel_name_kept);
            self.topic.look(&now.topic, topic_kept);
        } else {
            self.name.settle(&now.name, channel_name_kept);
            self.topic.settle(&now.topic, topic_kept);
        }
    }
}
