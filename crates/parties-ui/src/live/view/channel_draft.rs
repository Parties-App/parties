use parties_proto::v2;

use super::Typed;
use crate::live::effect::SettingsSave;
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

    /// Lets go of what the party has by now.
    pub fn follow(&mut self, now: &v2::Channel) {
        self.name.follow(&now.name, channel_name_kept);
        self.topic.follow(&now.topic, topic_kept);
    }

    pub fn save_ended(&mut self, save: SettingsSave, is_taken: bool) {
        self.name.save_ended(save, is_taken, channel_name_kept);
        self.topic.save_ended(save, is_taken, topic_kept);
    }
}
