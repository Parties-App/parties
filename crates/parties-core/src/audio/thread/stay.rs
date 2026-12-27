//! What the audio thread does about the stay in a voice room
//! ([`Stay`](super::super::stay::Stay)): it tells the devices there are, takes
//! in what the user chose in a view of the system, and says where the sound
//! really goes.

use core::time::Duration;
use std::time::Instant;

use parties_audio::device::{AudioBackend, DeviceChoice, DeviceId, Direction};

use super::super::DeviceProblem;
use super::super::service::lock;
use super::Control;

/// How long a device may take to take the sound that was sent to it: a headset
/// needs two seconds, and a system counts as one that insists after that.
/// Chosen, not measured.
const TO_ARRIVE: Duration = Duration::from_secs(3);

impl Control {
    /// The devices of playback were listed. The stay may be heard elsewhere
    /// for it, and whoever listed them opens them next.
    pub(super) fn tell_the_stay(&mut self) {
        let mut wanted = lock(&self.inner.wanted);
        wanted.stay.listed(&self.playback.list);
        if *wanted.heard_on() != self.output {
            self.output = wanted.heard_on().clone();
        }
    }

    /// The user sent the sound elsewhere in a view of the system. It is there
    /// already, so nothing is opened for it; a stream that opens again goes
    /// there too.
    pub(super) fn take_what_was_chosen_elsewhere(&mut self) {
        let Some(device) = self.manager.backend().chosen_elsewhere() else {
            return;
        };
        // It may be a device that came with this very poll.
        self.list(Direction::Playback);
        self.arrives_by = Some(Instant::now());
        let mut wanted = lock(&self.inner.wanted);
        wanted.stay.choose(device);
        self.output = wanted.heard_on().clone();
        let applied = &mut self.playback.applied;
        *applied = applied.take().map(|_| self.output.clone());
    }

    /// Tells the stay where the sound goes for the wish the speakers were opened
    /// for: to the device that was opened, or where the system has it once that
    /// one had its time.
    pub(super) fn tell_the_stay_where_it_is_heard(&mut self) {
        let active = self.manager.device(Direction::Playback);
        let (Some(wish), Some(active)) = (&self.playback.applied, active) else {
            return;
        };
        let used = self.used(Direction::Playback);
        let elsewhere = used.filter(|used| *used != active.id);
        let heard = match elsewhere {
            None => {
                self.arrives_by = None;
                active.id.clone()
            }
            Some(elsewhere) => {
                let now = Instant::now();
                let by = *self.arrives_by.get_or_insert(now + TO_ARRIVE);
                if now >= by {
                    elsewhere
                } else {
                    active.id.clone()
                }
            }
        };
        let mut wanted = lock(&self.inner.wanted);
        wanted.stay.is_heard(wish.clone(), heard);
    }

    /// Where the sound of a direction goes, as far as the system says it.
    pub(super) fn used(&self, direction: Direction) -> Option<DeviceId> {
        let heard = direction == Direction::Playback && self.manager.device(direction).is_some();
        heard.then(|| self.manager.backend().used()).flatten()
    }

    /// The system may have sent the sound elsewhere without a device that came
    /// or went: the state says so.
    pub(super) fn show_where_it_goes(&self) {
        let shown = self.inner.state.borrow().output.used.clone();
        if shown != self.used(Direction::Playback) {
            self.publish(Direction::Playback);
        }
    }

    /// Whether another wish for the sound of a phone leaves it where it is: the
    /// user chose what the default was, or the other way round. Then nothing is
    /// opened, which would be a gap in what is heard.
    pub(super) fn is_heard_there(&mut self, direction: Direction) -> bool {
        if direction == Direction::Capture || self.playback.applied.is_none() {
            return false;
        }
        let Some(active) = self.manager.device(direction) else {
            return false;
        };
        let list = &self.playback.list;
        let (choice, missing) = self.output.resolve(list);
        let wished = match &choice {
            DeviceChoice::Default => list.default.as_ref(),
            DeviceChoice::Specific(id) => Some(id),
        };
        let is_there = active.kind.is_some()
            && missing.is_none()
            && wished == Some(&active.id)
            && self.used(direction).is_none_or(|used| used == active.id);
        if is_there {
            self.playback.applied = Some(self.output.clone());
            // What stood in for a device that did not open is what is wished
            // now.
            if matches!(self.playback.problem, Some(DeviceProblem::FellBack { .. })) {
                self.playback.problem = None;
                self.publish(direction);
            }
        }
        is_there
    }
}

#[cfg(test)]
mod tests;
