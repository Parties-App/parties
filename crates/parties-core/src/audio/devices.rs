//! What the state says of the devices of a direction.

use parties_audio::device::{DeviceChoice, DeviceError, DeviceId, DeviceInfo};

/// Why a direction does not run on the device the user chose, or does not
/// run at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceProblem {
    /// The chosen device is not there, or does not open: the default
    /// device is used. Once the chosen one is back it is used again.
    FellBack {
        /// The name of the chosen device, or its identifier when the
        /// system no longer says its name.
        wanted: String,
        /// Why it did not open; `None` when it is not in the list.
        error: Option<DeviceError>,
    },
    /// No device of this direction opens. Nothing is captured, or nothing
    /// is played.
    Unavailable(DeviceError),
    /// The devices could not be listed.
    ListFailed(DeviceError),
    /// The device runs at a sample rate the audio worker cannot convert.
    UnsupportedRate(u32),
}

/// The devices of one direction: what there is, what the user chose, and
/// what runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceState {
    /// The devices, in the order of the system. The list is read when the
    /// engine's audio is first used, when
    /// [`AudioControl::refresh_devices`](super::AudioControl::refresh_devices)
    /// is called, and every second while the devices run.
    pub devices: Vec<DeviceInfo>,
    /// The device the system uses by default.
    pub default: Option<DeviceId>,
    /// What the user chose: a device, or whatever the system's default is,
    /// also when that changes.
    pub choice: DeviceChoice,
    /// The name of the chosen device as the client database kept it, until
    /// a device of that name is found.
    pub wanted_name: Option<String>,
    /// The device that runs right now. `None` while the devices are
    /// closed, which they are outside a voice room.
    pub active: Option<DeviceInfo>,
    /// Where the sound really goes now, on a phone: its system may send it
    /// elsewhere than it was opened, and a headset takes a while to answer.
    /// `None` while that is not known, while nothing runs, and on a computer.
    pub used: Option<DeviceId>,
    /// What is wrong, if anything.
    pub problem: Option<DeviceProblem>,
}
