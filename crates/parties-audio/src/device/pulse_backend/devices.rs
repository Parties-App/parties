//! Which of the server's sinks and sources are speakers and microphones to a
//! user, and which one is the default.

use std::ffi::CString;
use std::time::Instant;

use pulseaudio::protocol::{SinkInfo, SourceInfo};

use super::server::{Connection, wait};
use crate::device::{DeviceChoice, DeviceError, DeviceId, DeviceInfo, DeviceList, Direction};

/// The sink both servers make when the computer has none. What is played
/// there is heard by nobody.
const NO_SPEAKERS: &str = "auto_null";

/// A device and what the server calls it for as long as it is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Device {
    pub(super) info: DeviceInfo,
    pub(super) index: u32,
}

impl Device {
    /// The name of the server is the identifier: it stays the same over a
    /// restart, and the description is what the settings of the desktop show.
    fn new(index: u32, name: &CString, description: Option<&CString>) -> Self {
        let name = name.to_string_lossy();
        let shown = description.map_or_else(|| name.clone(), |text| text.to_string_lossy());
        Self {
            info: DeviceInfo::new(name.clone(), shown),
            index,
        }
    }
}

/// Where a stream is: on the device it was opened on, or on another one the
/// server put before that.
#[derive(Clone, Debug)]
pub(super) struct Place {
    pub(super) device: Device,
    /// What the server calls the sink or the source the stream is on.
    pub(super) at: u32,
}

impl Place {
    pub(super) const fn is_as_asked(&self) -> bool {
        self.at == self.device.index
    }

    /// Whether both are still there. A device that went and came back
    /// between two lists has another index.
    pub(super) fn stands(&self, listing: &Listing) -> bool {
        listing.devices.contains(&self.device) && listing.has(self.at)
    }
}

/// The devices of a direction at one moment.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Listing {
    pub(super) devices: Vec<Device>,
    pub(super) default: Option<DeviceId>,
}

impl Listing {
    pub(super) fn read(
        connection: &Connection,
        direction: Direction,
        deadline: Instant,
    ) -> Result<Self, DeviceError> {
        let client = connection.client();
        let server = wait(client.server_info(), deadline)?;
        Ok(match direction {
            Direction::Capture => Self::microphones(
                &wait(client.list_sources(), deadline)?,
                server.default_source_name.as_ref(),
            ),
            Direction::Playback => Self::speakers(
                &wait(client.list_sinks(), deadline)?,
                server.default_sink_name.as_ref(),
            ),
        })
    }

    /// The sources without the monitors, which give what the speakers play.
    /// Without a microphone a monitor is the server's default source, and
    /// opening it would send the sound of the computer to the room.
    pub(super) fn microphones(sources: &[SourceInfo], default: Option<&CString>) -> Self {
        let of = |source: &SourceInfo| {
            Device::new(source.index, &source.name, source.description.as_ref())
        };
        let microphones = sources
            .iter()
            .filter(|source| source.monitor_of_sink_index.is_none());
        Self::new(microphones.map(of).collect(), default)
    }

    pub(super) fn speakers(sinks: &[SinkInfo], default: Option<&CString>) -> Self {
        let of = |sink: &SinkInfo| Device::new(sink.index, &sink.name, sink.description.as_ref());
        let speakers = sinks
            .iter()
            .filter(|sink| sink.name.as_bytes() != NO_SPEAKERS.as_bytes());
        Self::new(speakers.map(of).collect(), default)
    }

    pub(super) fn has(&self, index: u32) -> bool {
        self.devices.iter().any(|device| device.index == index)
    }

    /// The device a choice means.
    pub(super) fn resolve(
        &self,
        direction: Direction,
        choice: &DeviceChoice,
    ) -> Result<Device, DeviceError> {
        let (wanted, missing) = match choice {
            DeviceChoice::Default => (self.default.as_ref(), DeviceError::NoDevice(direction)),
            DeviceChoice::Specific(id) => (Some(id), DeviceError::NotFound(id.clone())),
        };
        wanted
            .and_then(|id| self.devices.iter().find(|device| device.info.id == *id))
            .cloned()
            .ok_or(missing)
    }

    /// The server's default may be none of the devices: a monitor, also while
    /// there is a microphone. The first device takes its place, so that who
    /// chose nothing is heard.
    fn new(devices: Vec<Device>, default: Option<&CString>) -> Self {
        let default = default
            .map(|name| DeviceId::new(name.to_string_lossy()))
            .filter(|id| devices.iter().any(|device| device.info.id == *id))
            .or_else(|| devices.first().map(|device| device.info.id.clone()));
        Self { devices, default }
    }
}

impl From<Listing> for DeviceList {
    fn from(listing: Listing) -> Self {
        Self {
            devices: listing
                .devices
                .into_iter()
                .map(|device| device.info)
                .collect(),
            default: listing.default,
        }
    }
}
