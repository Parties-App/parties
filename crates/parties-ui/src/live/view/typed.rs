//! What is typed into a field that shows something the party has.

use std::borrow::Cow;

use crate::live::effect::SettingsSave;

/// The text in the form the party would keep.
pub type Kept = fn(&str) -> Cow<'_, str>;

/// What the user typed into a field and did not save. Without a text the
/// field shows what the party has.
///
/// What the party would keep as it has it already is no change: a space at
/// the end may be the one before the next word, so the field keeps it. When
/// somebody else changes the party then, the field follows, and no save takes
/// that back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Typed {
    text: Option<String>,
    /// The party had the text already when it was last looked at.
    is_no_change: bool,
    /// Until its save is over or the party has it, what the party still has is
    /// a change too.
    sent: Option<Sent>,
}

/// A text that is on its way to the party.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sent {
    text: String,
    /// What the party had when it was sent.
    before: String,
    save: SettingsSave,
}

impl Typed {
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    pub fn set(&mut self, text: String) {
        self.text = Some(text);
        self.is_no_change = false;
    }

    /// What a save has to send of the field, in the form the party would keep.
    /// Nothing when it is no change, or on its way already.
    pub fn wanted(&self, kept: Kept) -> Option<String> {
        let text = self.text().filter(|_| !self.is_no_change);
        let text = text.map(|text| kept(text).into_owned());
        text.filter(|text| self.sent.as_ref().is_none_or(|sent| sent.text != *text))
    }

    /// What `save` sends of this field, which shows it from now on. With
    /// nothing to send it shows what is on its way, or else what the party
    /// has, which is `now`.
    pub fn send(&mut self, text: Option<String>, now: &str, save: SettingsSave) {
        if let Some(text) = text {
            let before = now.to_owned();
            self.sent = Some(Sent { text, before, save });
        }
        self.text = self.sent.as_ref().map(|sent| sent.text.clone());
        self.is_no_change = false;
    }

    /// A save has ended. Where the party took what it sent, that is no change
    /// any more, unless something else was typed since: the next
    /// [`Self::follow`] lets go of it, also when somebody else changed the
    /// party meanwhile. Where it did not, it can be sent again.
    pub fn save_ended(&mut self, save: SettingsSave, is_taken: bool, kept: Kept) {
        let sent = self.sent.take_if(|sent| sent.save == save);
        if let Some(sent) = sent.filter(|_| is_taken) {
            self.is_no_change = self.text().is_some_and(|text| kept(text) == sent.text);
        }
    }

    /// Compares the text with what the party has. Lets go of one that the
    /// party has by now, and of one that was no change when it has another.
    /// While one is on its way, that is when the party has it: the answer may
    /// be late, or never come.
    pub fn follow(&mut self, now: &str, kept: Kept) {
        (self.sent).take_if(|sent| sent.text == now && sent.before != now);
        if self.sent.is_some() {
            return;
        }
        let is_kept = self.text().is_some_and(|text| kept(text) == now);
        let is_over = self.is_no_change && !is_kept;
        self.text.take_if(|text| is_over || text == now);
        self.is_no_change = is_kept;
    }
}
