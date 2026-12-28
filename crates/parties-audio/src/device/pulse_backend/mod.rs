//! The real devices of a Linux desktop, through its sound server.
//!
//! PipeWire and PulseAudio both speak the protocol of PulseAudio, and every
//! desktop this client is for runs one of them. So there is one backend, on
//! the crate `pulseaudio`, which speaks that protocol itself: no library of
//! the system is linked or loaded. Why not ALSA or PipeWire's own library is
//! in `docs/spikes/021-voice-on-linux.md`.
//!
//! | Module | What it holds |
//! |---|---|
//! | this one | [`PulseBackend`] |
//! | `server` | Where the server is, a connection to it, and how long an answer may take |
//! | `devices` | Which of the server's sinks and sources are devices to a user |
//! | `stream` | An open stream and its two callbacks |
//!
//! # Formats
//!
//! 48 kHz, 32-bit float, one channel in and two out: the server converts for
//! the device.
//!
//! # Connections
//!
//! The lists go over one connection, and every stream has its own. The
//! callbacks of a stream run on the thread of its connection, which so reads
//! no list while the stream runs: only when its start failed, to see whether
//! the device went. And a stream ends for certain when its connection is
//! closed.
//!
//! # A device or a server that goes away
//!
//! A server that ends closes the connections, and the streams say
//! [`StreamStatus::Lost`] at once. A device that goes away takes its streams
//! with it, for they may not be moved. `pulseaudio` 0.3 does not tell, so it is
//! found when the devices are listed next. The owner opens the stream again
//! either way ([`super::manager`]).
//!
//! Without a server there are no devices: the lists are empty, so that a
//! server that comes brings devices, and opening one says
//! [`DeviceError::NoServer`].
//!
//! # Trust
//!
//! The server is the user's own: it is found where only they or the system
//! can put one, and it hears and plays everything anyway. So what it says is
//! not held to be hostile. `pulseaudio` 0.3 makes a message as long as the
//! server asks for and has no bound for it, up to the 4 GiB its field can say.
//! What we do not rely on is that it answers: `server` has a limit for that.

mod devices;
mod server;
mod stream;
#[cfg(test)]
mod tests;

use core::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::Instant;

use self::devices::{Device, Listing, Place};
use self::server::{Connection, deadline};
use self::stream::Opened;
use super::{
    AudioBackend, CaptureStream, DeviceChoice, DeviceError, DeviceList, Direction, PlaybackStream,
    StreamHealth, StreamStatus,
};

/// An open stream, as the lists of the devices are compared with it.
struct Placed {
    direction: Direction,
    place: Place,
    health: Weak<StreamHealth>,
}

/// The sound server of the desktop.
pub struct PulseBackend {
    /// Where the server listens, whether it runs or not.
    socket: Option<PathBuf>,
    /// The connection of the lists, while it works.
    lists: RefCell<Option<Connection>>,
    placed: RefCell<Vec<Placed>>,
}

impl core::fmt::Debug for PulseBackend {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PulseBackend").finish_non_exhaustive()
    }
}

impl Default for PulseBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl PulseBackend {
    /// The sound server of the user who runs the program. Nothing is
    /// connected yet.
    #[must_use]
    pub fn new() -> Self {
        Self::at(server::socket(|name| std::env::var(name).ok()))
    }

    fn at(socket: Option<PathBuf>) -> Self {
        Self {
            socket,
            lists: RefCell::new(None),
            placed: RefCell::new(Vec::new()),
        }
    }

    fn connect(&self, deadline: Instant) -> Result<Connection, DeviceError> {
        let socket = self.socket.as_deref().ok_or(DeviceError::NoServer)?;
        Connection::open(socket, deadline)
    }

    /// The devices of a direction, over the connection of the lists. A
    /// connection that failed is not used again.
    fn listing(&self, direction: Direction, deadline: Instant) -> Result<Listing, DeviceError> {
        let connection = match self.lists.take() {
            Some(connection) => connection,
            None => self.connect(deadline)?,
        };
        let listing = Listing::read(&connection, direction, deadline)?;
        self.lists.replace(Some(connection));
        Ok(listing)
    }

    /// Tells the streams of a direction whose device went away.
    fn compare(&self, direction: Direction, listing: &Listing) {
        self.placed.borrow_mut().retain(|placed| {
            let Some(health) = placed.health.upgrade() else {
                return false;
            };
            if placed.direction != direction || placed.place.stands(listing) {
                return true;
            }
            health.set_status(StreamStatus::Lost);
            false
        });
    }

    /// Opens a stream with `create`. When it does not end up where it was
    /// asked to, the devices are looked at again.
    ///
    /// - The server put another of its devices before the one asked for, a
    ///   filter the user set up: that is as good as the device.
    /// - The stream is on something that is no device to a user. For a
    ///   microphone that is above all the monitor of the speakers: it is not
    ///   opened, whatever put it there.
    /// - The device went, as one does that is being plugged in or changes its
    ///   profile: the stream is asked for once more. When the device went
    ///   again, what is given is a stream that is lost already, not an error.
    ///   Who watches the devices looks once a second and at the names, and
    ///   would never learn that this one was away.
    fn open<S>(
        &self,
        direction: Direction,
        choice: &DeviceChoice,
        create: impl Fn(Connection, &Device, Instant) -> Result<Opened<S>, DeviceError>,
        lost: impl FnOnce(Device) -> S,
    ) -> Result<S, DeviceError> {
        let deadline = deadline();
        let listing = self.listing(direction, deadline)?;
        let mut device = listing.resolve(direction, choice)?;
        for is_last in [false, true] {
            let answer = create(self.connect(deadline)?, &device, deadline);
            if matches!(&answer, Ok(opened) if opened.place.is_as_asked()) {
                return answer.map(|opened| self.keep(direction, opened));
            }
            let listing = self.listing(direction, deadline)?;
            if !listing.devices.contains(&device) {
                let Ok(back) = listing.resolve(direction, choice) else {
                    break;
                };
                device = back;
                continue;
            }
            let problem = match answer {
                Ok(opened) if listing.has(opened.place.at) => {
                    let device = &device.info.name;
                    tracing::info!(%device, "the sound server put another device before this one");
                    return Ok(self.keep(direction, opened));
                }
                Ok(_) => DeviceError::Backend(format!(
                    "the sound server did not put the stream on {}",
                    device.info.name
                )),
                Err(error) => error,
            };
            // The list may be behind a device that is going.
            if is_last {
                return Err(problem);
            }
        }
        Ok(lost(device))
    }

    /// Remembers a stream, for the next lists of the devices, and forgets
    /// those that were dropped: who only plays now and then lists none.
    fn keep<S>(&self, direction: Direction, opened: Opened<S>) -> S {
        let mut placed = self.placed.borrow_mut();
        placed.retain(|placed| placed.health.strong_count() > 0);
        placed.push(Placed {
            direction,
            place: opened.place,
            health: Arc::downgrade(&opened.health),
        });
        opened.stream
    }
}

impl AudioBackend for PulseBackend {
    fn devices(&self, direction: Direction) -> Result<DeviceList, DeviceError> {
        match self.listing(direction, deadline()) {
            Ok(listing) => {
                self.compare(direction, &listing);
                Ok(listing.into())
            }
            Err(DeviceError::NoServer) => Ok(DeviceList::default()),
            Err(error) => Err(error),
        }
    }

    fn open_capture(&mut self, choice: &DeviceChoice) -> Result<CaptureStream, DeviceError> {
        self.open(
            Direction::Capture,
            choice,
            stream::capture,
            stream::lost_capture,
        )
    }

    fn open_playback(&mut self, choice: &DeviceChoice) -> Result<PlaybackStream, DeviceError> {
        self.open(
            Direction::Playback,
            choice,
            stream::playback,
            stream::lost_playback,
        )
    }
}
