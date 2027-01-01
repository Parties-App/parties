//! What is written in a field.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use lurq::{components::TextInputController, core::Signal};
use parties_plugin_api::page::{Action, Element, TextField};

use super::{
    Control, Set,
    heard::{Heard, Word},
    number_of, set,
    written::{has_phrase, heard},
};
use crate::components::plugin_page::board::{PageBoard, locked};

/// How long the echo of a letter can be under way. A call of the plugin has a
/// tenth of a second, and then it may have to wait for its share of the
/// processor. Longer than that, and a word of its own that the person once wrote
/// would be taken for an echo.
const ECHOES_FOR: Duration = Duration::from_secs(5);

/// See the module. It has no `Debug`: what is in it can be a secret.
pub(super) struct Field {
    parts: FieldParts,
    heard: Heard,
    most: u16,
    /// What the page wants in it once it is drawn.
    waits: Option<Waits>,
    /// What is left of a recovery phrase is in it: nothing of it is told.
    has_phrase: bool,
    /// One was in it, and taking back a change can bring it back.
    had_phrase: bool,
}

struct Waits {
    text: String,
    is_own: bool,
}

/// What a field is drawn with. Every copy is the same.
#[derive(Clone)]
pub(in super::super) struct FieldParts {
    pub text: Signal<String>,
    pub edits: TextInputController,
    /// It says that it told nobody of a recovery phrase.
    pub warns: Signal<bool>,
}

/// What a person did to a field.
pub(in super::super) struct Typed<'a> {
    /// All that is in it now.
    pub text: &'a str,
    /// What was put in is a recovery phrase, whatever it stands beside.
    pub is_phrase: bool,
    /// Nothing of what was in it is left.
    pub is_new: bool,
    /// A change was taken back, or made again.
    pub is_taken_back: bool,
}

impl Field {
    /// What is put in it is a recovery phrase, or what is left of one.
    fn holds_phrase(&self, typed: &Typed<'_>) -> bool {
        typed.is_phrase
            || has_phrase(typed.text)
            || self.has_phrase && !typed.is_new && !typed.text.is_empty()
            || self.had_phrase && typed.is_taken_back && !typed.text.is_empty()
    }

    fn keeps_to_itself(&mut self) {
        self.has_phrase = true;
        self.had_phrase = true;
        self.heard.holds_back();
    }

    /// What of `text` the client part hears.
    fn tells(&mut self, text: &str, now: Instant) -> String {
        let told = heard(text, self.most);
        self.heard.tells(number_of(told), now);
        told.to_owned()
    }
}

impl Control for Field {
    /// With the number of its value.
    type Said<'a> = (&'a TextField, u64);

    fn of((field, number): Self::Said<'_>) -> Self {
        Self {
            parts: FieldParts {
                text: Signal::new(field.value.clone()),
                edits: TextInputController::new(),
                warns: Signal::new(false),
            },
            heard: Heard::of(number, ECHOES_FOR),
            most: field.most,
            waits: None,
            has_phrase: false,
            had_phrase: false,
        }
    }

    fn begins_anew(&mut self, (field, number): Self::Said<'_>) {
        self.heard = Heard::of(number, ECHOES_FOR);
        self.most = field.most;
        self.waits = Some(Waits {
            text: field.value.clone(),
            is_own: true,
        });
    }

    fn says(&mut self, (field, number): Self::Said<'_>, now: Instant) {
        self.most = field.most;
        // After Enter an empty field is a word of its own, also where the person had
        // emptied it before.
        let word = if field.value.is_empty() && self.heard.is_entered() {
            self.heard.own(number)
        } else {
            self.heard.says(number, now)
        };
        match word {
            Word::Same => {}
            Word::Late => self.waits = None,
            Word::Counts => {
                self.waits = Some(Waits {
                    text: field.value.clone(),
                    is_own: self.heard.is_own(),
                });
            }
        }
    }

    fn sets(&mut self, sets: &mut Vec<Set>) {
        let Some(waits) = self.waits.take() else {
            return;
        };
        self.heard.is_shown();
        self.has_phrase = false;
        sets.push(Set::Text(self.parts.text.clone(), waits.text));
        sets.push(Set::On(self.parts.warns.clone(), false));
    }
}

impl PageBoard {
    /// What draws the field with this key. `None` once no page has it.
    pub(in super::super) fn field(&self, key: &str) -> Option<FieldParts> {
        let mut held = locked(&self.board().controls.0);
        held.fields.get(key).map(|field| field.parts.clone())
    }

    /// The person changed what is in the field.
    pub(in super::super) fn typed(&self, key: &Arc<str>, typed: &Typed<'_>) {
        if !self.can_be_written_in(key) {
            return;
        }
        let now = self.board().turns.now();
        let mut held = locked(&self.board().controls.0);
        let Some(field) = held.fields.get(key) else {
            return;
        };
        // An echo is older than this, and a word of the page's own is not.
        field.waits.take_if(|waits| !waits.is_own);
        let told = if field.holds_phrase(typed) {
            field.keeps_to_itself();
            None
        } else {
            field.has_phrase = false;
            Some(field.tells(typed.text, now))
        };
        let warns = field.parts.warns.clone();
        drop(held);
        set(&warns, told.is_none());
        if let Some(text) = told {
            self.board().acts(Action::Typed(key.to_string(), text));
        }
    }

    /// The person had the field emptied.
    pub(in super::super) fn emptied(&self, key: &Arc<str>) {
        if let Some(parts) = self.field(key) {
            set(&parts.text, String::new());
            self.typed(
                key,
                &Typed {
                    text: "",
                    is_phrase: false,
                    is_new: true,
                    is_taken_back: false,
                },
            );
        }
    }

    /// A recovery phrase was to be put in the field and has no room there.
    pub(in super::super) fn refused_phrase(&self, key: &str) {
        if let Some(parts) = self.field(key) {
            set(&parts.warns, true);
        }
    }

    /// The person pressed Enter in the field.
    pub(in super::super) fn entered(&self, key: &Arc<str>) {
        if !self.can_be_written_in(key) {
            return;
        }
        let mut held = locked(&self.board().controls.0);
        let Some(field) = held.fields.get(key) else {
            return;
        };
        let text = field.parts.text.get_untracked();
        if field.has_phrase || has_phrase(&text) {
            field.keeps_to_itself();
            let warns = field.parts.warns.clone();
            drop(held);
            return set(&warns, true);
        }
        field.heard.enters();
        let text = heard(&text, field.most).to_owned();
        drop(held);
        self.board().acts(Action::Entered(key.to_string(), text));
    }

    fn can_be_written_in(&self, key: &str) -> bool {
        let shown = self.board().shown();
        let node = shown.node(key).map(|(_, node)| &node.element);
        matches!(node, Some(Element::TextField(_)))
    }
}
