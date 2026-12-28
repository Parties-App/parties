//! What the keys that are down mean to the shortcuts.
//!
//! # A reading that says nothing
//!
//! The system may not say what is down ([`super::KeySource::read`]). That is
//! no key going up. Of a chord that was down then:
//!
//! - *push to talk* lets go, as if its key went up: nobody is heard on the
//!   word of a system that is silent. It opens again as it opens at first;
//! - *push to mute* stays, for the same reason, until a reading shows one of
//!   its keys up;
//! - *a toggle* is not armed again before such a reading: it would fire a
//!   second time for one press.
//!
//! The two that stay also outlast a change of the other shortcuts and a
//! capture ([`Hold::Unheard`]). What ends them besides is their own shortcut
//! going: taken away, given other keys, or not watched in the input mode.

use std::time::{Duration, Instant};

use parties_store::settings::{Chord, HotkeyAction, Modifiers};

use super::{Binding, KeyState, is_held};

#[cfg(test)]
mod tests;

/// Whether a held chord is engaged.
#[must_use]
pub fn hold_active(was_active: bool, keys_down: bool, modifiers: Modifiers, chord: &Chord) -> bool {
    keys_down && (was_active || modifiers.contains(chord.modifiers()))
}

/// Whether the exact chord is down.
#[must_use]
pub fn toggle_down(keys_down: bool, modifiers: Modifiers, chord: &Chord) -> bool {
    keys_down && modifiers == chord.modifiers()
}

/// What the shortcuts say happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyEvent {
    /// Push to talk: the microphone opens (`true`) or closes.
    Talking(bool),
    /// Push to mute: its key went down (`true`) or up.
    PushToMute(bool),
    /// A toggle was pressed.
    Toggle(HotkeyAction),
}

/// What is known of a chord.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Hold {
    /// It was not down at the last reading.
    #[default]
    Up,
    /// It was down at the last reading.
    Down,
    /// It was down when the system stopped saying what is. Never push to talk.
    Unheard,
}

/// Follows the keys and says what the shortcuts mean. Pure: the keys and
/// the time are arguments.
#[derive(Debug)]
pub struct Matcher {
    bindings: Vec<Binding>,
    /// One for each binding.
    holds: Vec<Hold>,
    release_delay: Duration,
    /// Push to talk is open.
    talking: bool,
    /// When the push-to-talk chord went up while still talking.
    released_at: Option<Instant>,
}

impl Matcher {
    /// A matcher of `bindings`. Push to talk stays open for
    /// `release_delay` after its chord went up.
    #[must_use]
    pub fn new(bindings: Vec<Binding>, release_delay: Duration) -> Self {
        Self {
            holds: vec![Hold::Up; bindings.len()],
            bindings,
            release_delay,
            talking: false,
            released_at: None,
        }
    }

    /// The shortcuts that are watched for.
    #[must_use]
    pub fn bindings(&self) -> &[Binding] {
        &self.bindings
    }

    /// One reading of the keys at `now`, `None` if the system does not say
    /// what is down: what happened since the last one is added to `events`.
    pub fn step(
        &mut self,
        keys: Option<&dyn KeyState>,
        now: Instant,
        events: &mut Vec<HotkeyEvent>,
    ) {
        match keys {
            Some(keys) => self.hear(keys, now, events),
            None => self.hear_nothing(now),
        }
        if let Some(released) = self.released_at
            && now.saturating_duration_since(released) >= self.release_delay
        {
            self.released_at = None;
            self.talking = false;
            events.push(HotkeyEvent::Talking(false));
        }
    }

    fn hear(&mut self, keys: &dyn KeyState, now: Instant, events: &mut Vec<HotkeyEvent>) {
        self.lift_unheard(keys, events);
        let modifiers = keys.modifiers();
        for (binding, hold) in self.bindings.iter().zip(&mut self.holds) {
            let keys_down = all_down(keys, &binding.chord);
            if is_held(binding.action) {
                let was_down = *hold != Hold::Up;
                let is_down = hold_active(was_down, keys_down, modifiers, &binding.chord);
                *hold = if is_down { Hold::Down } else { Hold::Up };
                if is_down == was_down {
                    continue;
                }
                match binding.action {
                    HotkeyAction::PushToTalk if is_down => {
                        self.released_at = None;
                        if !self.talking {
                            self.talking = true;
                            events.push(HotkeyEvent::Talking(true));
                        }
                    }
                    HotkeyAction::PushToTalk => self.released_at = Some(now),
                    _ => events.push(HotkeyEvent::PushToMute(is_down)),
                }
            } else if *hold != Hold::Unheard {
                let is_down = toggle_down(keys_down, modifiers, &binding.chord);
                if is_down && *hold == Hold::Up {
                    events.push(HotkeyEvent::Toggle(binding.action));
                }
                *hold = if is_down { Hold::Down } else { Hold::Up };
            }
        }
    }

    /// The system does not say what is down.
    pub fn hear_nothing(&mut self, now: Instant) {
        for (binding, hold) in self.bindings.iter().zip(&mut self.holds) {
            if *hold != Hold::Down {
                continue;
            }
            if binding.action == HotkeyAction::PushToTalk {
                *hold = Hold::Up;
                self.released_at = Some(now);
            } else {
                *hold = Hold::Unheard;
            }
        }
    }

    /// Ends what was held on since the system fell silent, where `keys` show
    /// that it was let go of. A reading that is not for the shortcuts, because
    /// a capture has the keys, says that much.
    pub fn lift_unheard(&mut self, keys: &dyn KeyState, events: &mut Vec<HotkeyEvent>) {
        for (binding, hold) in self.bindings.iter().zip(&mut self.holds) {
            if *hold == Hold::Unheard && !all_down(keys, &binding.chord) {
                *hold = Hold::Up;
                if binding.action == HotkeyAction::PushToMute {
                    events.push(HotkeyEvent::PushToMute(false));
                }
            }
        }
    }

    /// Ends what is held: the bindings are about to change, or the keys
    /// are no longer watched. A microphone that push to talk holds open is
    /// closed, a push to mute is lifted unless nobody knows of its key.
    pub fn release(&mut self, events: &mut Vec<HotkeyEvent>) {
        for (binding, hold) in self.bindings.iter().zip(&mut self.holds) {
            if *hold != Hold::Down {
                continue;
            }
            *hold = Hold::Up;
            if binding.action == HotkeyAction::PushToMute {
                events.push(HotkeyEvent::PushToMute(false));
            }
        }
        if self.talking {
            events.push(HotkeyEvent::Talking(false));
        }
        self.talking = false;
        self.released_at = None;
    }

    /// Watches for other shortcuts. What was held is released first; what
    /// nobody knows of goes on if its shortcut is among the new ones.
    pub fn watch(
        &mut self,
        bindings: Vec<Binding>,
        release_delay: Duration,
        events: &mut Vec<HotkeyEvent>,
    ) {
        self.release(events);
        let before = core::mem::replace(self, Self::new(bindings, release_delay));
        for (binding, hold) in before.bindings.iter().zip(before.holds) {
            if hold != Hold::Unheard {
                continue;
            }
            match self.bindings.iter().position(|other| other == binding) {
                Some(still) => self.holds[still] = hold,
                None if binding.action == HotkeyAction::PushToMute => {
                    events.push(HotkeyEvent::PushToMute(false));
                }
                None => {}
            }
        }
    }
}

fn all_down(keys: &dyn KeyState, chord: &Chord) -> bool {
    chord.keys().iter().all(|key| keys.is_down(*key))
}
