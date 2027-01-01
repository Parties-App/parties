//! The plugin, which hears things late and several at once, and its pages.

use std::sync::Arc;

use parties_plugin_api::page::{Action, Element, Page, TextRole};

use crate::{components::plugin_page::dice::Dice, fixtures::plugin_pages::Thing};

pub const FIELD: &str = "field";
pub const SLIDER: &str = "slider";
pub const SWITCH: &str = "switch";

/// What the plugin says of what is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Repeats {
    Letters,
    Entered,
    /// Its field is always empty.
    Nothing,
}

#[derive(Clone, Copy, Debug)]
pub struct Nature {
    pub repeats: Repeats,
    pub empties_after_enter: bool,
    pub way_ms: u64,
    /// So many of a hundred things are not taken from the person.
    pub refused: u64,
    /// So many of a hundred are taken and nothing comes of them.
    pub forgotten: u64,
}

impl Nature {
    /// What the plugin says of the field is the last thing that was written there.
    pub fn is_faithful(self) -> bool {
        self.repeats == Repeats::Letters && self.refused == 0 && self.forgotten == 0
    }
}

/// What a page says.
#[derive(Clone)]
pub struct Said {
    pub text: String,
    /// The text is a word of the plugin's own.
    pub is_word: bool,
    /// The number of what the person did that it repeats.
    pub repeats: u64,
    pub value: f32,
    pub is_on: bool,
    pub is_slider_enabled: bool,
    pub is_there: bool,
    /// The controls lie one deeper.
    is_deeper: bool,
    /// Makes it another page though it says the same of each control.
    count: u64,
}

impl Said {
    fn first() -> Self {
        Self {
            text: String::new(),
            is_word: true,
            repeats: 0,
            value: 50.0,
            is_on: false,
            is_slider_enabled: true,
            is_there: true,
            is_deeper: false,
            count: 0,
        }
    }

    fn repeats(&mut self, text: String, number: u64) {
        (self.text, self.repeats, self.is_word) = (text, number, false);
    }

    /// As whoever gets this page after `before` has to take it: what is there the
    /// first time is its own word, and the same again is not another one.
    fn after(mut self, before: &Self) -> Self {
        let is_same = before.is_word && before.text == self.text;
        self.is_word |= is_same || !before.is_there;
        self
    }

    /// Nobody can tell them from each other.
    fn is_same_page(&self, other: &Self) -> bool {
        let controls = |said: &Self| {
            let of_slider = (said.value, said.is_slider_enabled);
            (said.text.clone(), of_slider, said.is_on, said.is_deeper)
        };
        let is_same = self.is_there == other.is_there && self.count == other.count;
        is_same && (!self.is_there || controls(self) == controls(other))
    }

    /// It repeats something the person did up to there.
    pub fn repeats_up_to(&self, number: Option<u64>) -> bool {
        !self.is_word && number.is_some_and(|number| self.repeats <= number)
    }

    pub fn page(&self) -> Arc<Page> {
        let count = Thing::line("count", TextRole::Body, &self.count.to_string());
        let root = Thing::column("root").holding([count]);
        if !self.is_there {
            return root.page();
        }
        let slider = Thing::slider(SLIDER, "", self.value, [0.0, 100.0, 10.0]);
        let slider = slider.changed(|element| {
            if let Element::Slider(slider) = element {
                slider.enabled = self.is_slider_enabled;
            }
        });
        let controls = [
            Thing::field(FIELD, "", &self.text),
            slider,
            Thing::toggle(SWITCH, "", self.is_on),
        ];
        if self.is_deeper {
            root.holding([Thing::column("deeper").holding(controls)])
        } else {
            root.holding(controls)
        }
        .page()
    }
}

pub struct Plugin {
    pub nature: Nature,
    /// What it would say now.
    now: Said,
    /// The page it gave last.
    gave: Said,
    gives_at: Option<u64>,
    /// How many words of its own it had.
    words: u64,
}

impl Plugin {
    pub fn new(nature: Nature) -> Self {
        Self {
            nature,
            now: Said::first(),
            gave: Said::first(),
            gives_at: None,
            words: 0,
        }
    }

    pub fn gave(&self) -> Said {
        self.gave.clone()
    }

    /// When the next page is ready.
    pub fn gives_at(&self) -> Option<u64> {
        self.gives_at
    }

    /// Something by itself.
    pub fn does(&mut self, dice: &mut Dice, now_ms: u64) {
        let now = &mut self.now;
        match dice.throw(7) {
            0 => now.count += 1,
            1 if self.nature.repeats != Repeats::Nothing => {
                // Another one each time, so that it is never what the person wrote.
                self.words += 1;
                now.text = format!("!{}", self.words);
                now.is_word = true;
            }
            2 => now.value = dice.throw(11) as f32 * 10.0,
            3 => now.is_on ^= true,
            4 => now.is_slider_enabled ^= true,
            5 => now.is_there ^= true,
            _ => now.is_deeper ^= true,
        }
        self.is_to_give(dice, now_ms);
    }

    pub fn turns_off_the_slider(&mut self, dice: &mut Dice, now_ms: u64) {
        self.now.is_slider_enabled = false;
        self.is_to_give(dice, now_ms);
    }

    /// All that comes until then is in one page.
    fn is_to_give(&mut self, dice: &mut Dice, now_ms: u64) {
        let at = now_ms + dice.throw(60);
        self.gives_at.get_or_insert(at);
    }

    pub fn hears(&mut self, dice: &mut Dice, now_ms: u64, number: u64, action: Action) {
        let nature = self.nature;
        if dice.hits(nature.forgotten) {
            return;
        }
        let empties = nature.empties_after_enter || nature.repeats == Repeats::Nothing;
        let now = &mut self.now;
        match action {
            Action::Typed(_, text) if nature.repeats == Repeats::Letters => {
                now.repeats(text, number);
            }
            Action::Entered(..) if empties => (now.text, now.is_word) = (String::new(), true),
            Action::Entered(_, text) => now.repeats(text, number),
            Action::Moved(_, value) => now.value = value,
            Action::Toggled(_, is_on) => now.is_on = is_on,
            _ => {}
        }
        self.is_to_give(dice, now_ms);
    }

    /// The next page. One that is the same as the one before is given to nobody.
    pub fn gives(&mut self) -> Option<Said> {
        self.gives_at = None;
        let is_same = self.now.is_same_page(&self.gave);
        self.gave = self.now.clone().after(&self.gave);
        (!is_same).then(|| self.gave())
    }
}
