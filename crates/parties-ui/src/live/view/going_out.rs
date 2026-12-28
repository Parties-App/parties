//! The files of a message that was sent, until the engine has taken them.
//!
//! They stay uploads of the draft for a moment after "Send". A second press in
//! that moment, by a finger that was quick, is not to send them again: the
//! engine would refuse them, and the user would read that a message was not
//! sent which was.

use crate::live::effect::ChatKey;

/// The uploads that went out with the messages of the chat of the last one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GoingOut {
    chat: Option<ChatKey>,
    uploads: Vec<u64>,
}

impl GoingOut {
    /// Those of the `uploads` of a draft that went out with no message yet.
    pub fn left_of(&self, chat: ChatKey, uploads: &[u64]) -> Vec<u64> {
        let went = |id: &u64| self.chat == Some(chat) && self.uploads.contains(id);
        uploads.iter().filter(|id| !went(id)).copied().collect()
    }

    /// Every one of the `uploads` of a draft goes out now, or did before.
    /// What the draft has no more is forgotten.
    pub fn went(&mut self, chat: ChatKey, uploads: &[u64]) {
        self.chat = Some(chat);
        self.uploads = uploads.to_vec();
    }

    /// A message of `chat` with `uploads` was not taken, or nobody asked the
    /// engine to: these are the draft's again.
    pub fn came_back(&mut self, chat: ChatKey, uploads: &[u64]) {
        if self.chat == Some(chat) {
            self.uploads.retain(|id| !uploads.contains(id));
        }
    }
}
