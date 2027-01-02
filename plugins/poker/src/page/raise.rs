//! How much somebody raises to: what they moved the slider to, for as long as
//! it is the same turn.

use std::ops::RangeInclusive;

use poker_rules::{Choices, Raise};

use crate::talk::Turn;

/// What is asked for in a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Raising {
    pub turn: Turn,
    /// In front of the seat. None before anybody chose.
    pub to: Option<u64>,
    /// On the upright page: "Raise" was pressed, and there is the slider.
    pub is_open: bool,
}

impl Raising {
    pub const fn new(turn: Turn) -> Self {
        Self {
            turn,
            to: None,
            is_open: false,
        }
    }
}

/// From where to where one can raise, and in which steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub least: u64,
    pub half_pot: u64,
    /// All in.
    pub most: u64,
    /// The small blind.
    step: u64,
}

/// A slider of the client tells no more places apart than this.
const MOST_ON_A_SLIDER: u64 = 1_000_000;
/// So many places a slider has that is for more chips than that.
const PLACES: u64 = 1_000;

impl Range {
    /// None when one can only go all in, or not raise at all.
    pub fn of(choices: &Choices, small_blind: u64) -> Option<Self> {
        let Raise::Between {
            least,
            most,
            half_pot,
        } = choices.raise
        else {
            return None;
        };
        Some(Self {
            least,
            half_pot,
            most,
            step: small_blind.max(1),
        })
    }

    /// What was chosen, or the least.
    pub fn amount(&self, chosen: Option<u64>) -> u64 {
        chosen.unwrap_or(self.least).min(self.most).max(self.least)
    }

    /// How many chips the next place of the slider is from the first. With more
    /// chips than a slider can tell apart it has fewer places, and each is a
    /// number of whole steps.
    fn chips_a_place(&self) -> u64 {
        if self.most <= MOST_ON_A_SLIDER {
            return 1;
        }
        let steps = (self.most - self.least).div_ceil(self.step);
        steps.div_ceil(PLACES).max(1) * self.step
    }

    /// The ends of the slider, and the step on it. Mostly these are chips.
    pub fn on_slider(&self) -> (RangeInclusive<f32>, f32) {
        match self.chips_a_place() {
            1 => (self.least as f32..=self.most as f32, self.step as f32),
            chips => {
                let places = (self.most - self.least).div_ceil(chips);
                (0.0..=places as f32, 1.0)
            }
        }
    }

    /// Where the slider stands for so many chips.
    pub fn place_of(&self, amount: u64) -> f32 {
        let chips = self.chips_a_place();
        if chips == 1 {
            return amount as f32;
        }
        if amount >= self.most {
            return (self.most - self.least).div_ceil(chips) as f32;
        }
        ((amount - self.least) / chips) as f32
    }

    /// The chips for a place of the slider: the least raise and so many small
    /// blinds more, or all in at the end.
    pub fn amount_at(&self, place: f32) -> u64 {
        let (ends, _) = self.on_slider();
        if place >= *ends.end() {
            return self.most;
        }
        let chips = self.chips_a_place();
        // A number that is none, or below 0, is the beginning.
        let above = match chips {
            1 => {
                let steps = (place - self.least as f32) / self.step as f32;
                (steps.round() as u64).saturating_mul(self.step)
            }
            chips => (place.round() as u64).saturating_mul(chips),
        };
        self.least.saturating_add(above).min(self.most)
    }
}
