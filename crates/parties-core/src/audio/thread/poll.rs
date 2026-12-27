//! What the audio thread asks of the system between two rounds: each second,
//! and at once when the system said something.

use parties_audio::device::Direction;
use parties_audio::device::manager::DeviceNotice;

use super::super::DeviceProblem;
use super::Control;
use super::opening::direction_of;

impl Control {
    /// Asks the system what changed: devices that came and went, the
    /// default device, a stream that broke. A direction that waits is tried
    /// again when it `may_open` now: each try orders the route of a phone, and
    /// the word about that is what may have led here.
    pub(super) fn poll(&mut self, may_open: bool) {
        let mut notices = Vec::new();
        self.manager.poll(&mut notices);
        self.take_what_was_chosen_elsewhere();
        let mut touched = [false; 2];
        for notice in notices {
            match notice {
                DeviceNotice::Devices(event) => touched[direction_of(&event) as usize] = true,
                DeviceNotice::StreamBroken { direction, .. } => {
                    self.dir_mut(direction).applied = None;
                    touched[direction as usize] = true;
                }
                DeviceNotice::ListFailed { direction, error } => {
                    self.dir_mut(direction).problem = Some(DeviceProblem::ListFailed(error));
                    self.publish(direction);
                }
            }
        }
        for direction in [Direction::Capture, Direction::Playback] {
            let (is_touched, waits) = (touched[direction as usize], self.dir(direction).waits());
            if waits && !may_open {
                if is_touched {
                    self.list(direction);
                    self.publish(direction);
                }
            } else if is_touched || waits {
                self.revisit(direction);
            }
        }
        self.show_where_it_goes();
        self.tell_the_stay_where_it_is_heard();
    }
}
