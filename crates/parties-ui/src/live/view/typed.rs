//! What is typed into a field that shows something the party has.

use std::borrow::Cow;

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
    is: Is,
    /// Until the save is over or the party has it, what the party still has is
    /// a change too.
    sent: Option<Sent>,
}

/// A text that is on its way to the party.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Sent {
    text: String,
    /// What the party had when it was sent.
    before: String,
}

/// What a text is, next to what the party had when it was typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Is {
    /// Not looked at yet.
    #[default]
    New,
    NoChange,
    Change,
}

impl Typed {
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    pub fn set(&mut self, text: String) {
        self.text = Some(text);
        self.is = Is::New;
    }

    /// What a save has to send of the field, in the form the party would keep.
    /// Nothing when it is no change, or on its way already.
    pub fn wanted(&self, kept: Kept) -> Option<String> {
        let text = self.text().filter(|_| self.is != Is::NoChange);
        let text = text.map(|text| kept(text).into_owned());
        text.filter(|text| self.sent.as_ref().is_none_or(|sent| sent.text != *text))
    }

    /// What the save of the page sends of this field, which shows it from now
    /// on. With nothing to send it shows what is on its way, or else what the
    /// party has, which is `now`.
    pub fn send(&mut self, text: Option<String>, now: &str) {
        if let Some(text) = text {
            let before = now.to_owned();
            self.sent = Some(Sent { text, before });
        }
        self.text = self.sent.as_ref().map(|sent| sent.text.clone());
        self.is = Is::Change;
    }

    /// Looks at the text while a save is under way, which may have sent it or
    /// not. The answer may be late, or never come: once the party has what was
    /// sent, that is over.
    pub fn look(&mut self, now: &str, kept: Kept) {
        let sent = self.sent.as_ref();
        if sent.is_some_and(|sent| sent.text == now && sent.before != now) {
            self.settle(now, kept);
        } else if self.is == Is::New {
            let is_change = self.sent.is_some() || !self.is_kept_as(now, kept);
            self.is = if is_change { Is::Change } else { Is::NoChange };
        }
    }

    /// Lets go of a text that the party has by now, and of one that was no
    /// change when it has another. Nothing of the field is on its way.
    pub fn settle(&mut self, now: &str, kept: Kept) {
        let is_kept = self.is_kept_as(now, kept);
        let is_over = self.is == Is::NoChange && !is_kept;
        self.text.take_if(|text| is_over || text == now);
        self.is = if is_kept { Is::NoChange } else { Is::Change };
        self.sent = None;
    }

    fn is_kept_as(&self, now: &str, kept: Kept) -> bool {
        self.text().is_some_and(|text| kept(text) == now)
    }
}
