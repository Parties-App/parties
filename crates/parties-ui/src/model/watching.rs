//! The streams the user watches: those on the canvas in the middle of the
//! window, and those in windows of their own.

use super::{CameraInset, PageNumber, StreamSource, UserId};

/// The most streams that are watched at once, those in windows of their own
/// among them. Each may bring the camera of its owner, and the engine
/// watches sixteen.
pub const MAX_WATCHED: usize = 8;

/// Whether another stream can be watched beside `kept` others: all that are
/// watched where it is added, those in windows of their own where it takes
/// the place of the canvas.
pub const fn has_room_beside(kept: usize) -> bool {
    kept < MAX_WATCHED
}

/// Which stream: who shares it, and whether it is their screen or their
/// camera.
pub type StreamName = (UserId, StreamSource);

/// What the window gives all of the monitor to, and draws nothing else: one thing
/// at a time, and who asks last has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WholeScreen {
    Stream(StreamName),
    /// The page of an activity.
    Page(PageNumber),
}

impl From<StreamName> for WholeScreen {
    fn from(stream: StreamName) -> Self {
        Self::Stream(stream)
    }
}

/// The watched streams.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Watching {
    /// In the order they were added, at most [`MAX_WATCHED`]. One in a
    /// window of its own keeps its place among them.
    pub streams: Vec<StreamView>,
    /// The stream that fills the whole screen: the window draws nothing else,
    /// and the shell has made it as large as its monitor. One of those on the
    /// canvas.
    pub full_screen: Option<StreamName>,
    /// Which canvas it is, counted: a stream that is added or left changes
    /// the one there is; "Watch" makes another, and so does going back or
    /// forward to one ([`Place`](super::Place)).
    pub canvas: u64,
}

impl Watching {
    pub const fn is_empty(&self) -> bool {
        self.streams.is_empty()
    }

    pub fn get(&self, name: StreamName) -> Option<&StreamView> {
        self.streams.iter().find(|view| view.name() == name)
    }

    pub fn get_mut(&mut self, name: StreamName) -> Option<&mut StreamView> {
        self.streams.iter_mut().find(|view| view.name() == name)
    }

    /// The streams the main window draws, in their order.
    pub fn on_canvas(&self) -> impl Iterator<Item = &StreamView> {
        self.streams.iter().filter(|view| !view.popped_out)
    }

    /// The streams in windows of their own.
    pub fn apart(&self) -> impl Iterator<Item = &StreamView> {
        self.streams.iter().filter(|view| view.popped_out)
    }

    /// Leaves the streams `stays` denies.
    pub fn retain(&mut self, stays: impl Fn(&StreamView) -> bool) {
        self.streams.retain(stays);
        self.full_screen = self.full_screen.filter(|name| {
            self.streams
                .iter()
                .any(|view| view.name() == *name && !view.popped_out)
        });
    }
}

/// A stream the user watches, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamView {
    /// Who shares it: the stream is a [`RoomStream`](super::RoomStream) of
    /// the user's room.
    pub owner: UserId,
    /// What it is: the screen or the camera of its owner, who may share
    /// both.
    pub source: StreamSource,
    /// How loud its sound plays, in percent: 0 to
    /// [`StreamView::VOLUME_MAX`], 100 as it was sent.
    pub volume: i32,
    /// Whether the stream has sound the user can hear: a screen or a
    /// window somebody else shares with its sound. Without it the volume
    /// and the mute have nothing to act on.
    pub has_sound: bool,
    /// The user muted the sound of this stream for themselves.
    pub muted: bool,
    /// Its diagnostics card is open.
    pub diagnostics_open: bool,
    /// Why the stream has no picture right now, ready to show in its
    /// place: "This device cannot decode H.265 right now. The stream will
    /// switch." Empty while nothing is wrong.
    pub problem: String,
    /// The camera of the stream's owner, as a small picture in a corner of
    /// the stream: there while the stream is their screen, they have a
    /// camera on as well, and that camera is not watched itself.
    pub camera: Option<CameraInset>,
    /// The stream is in a window of its own: the main window draws no
    /// picture of it.
    pub popped_out: bool,
    pub stats: StreamStats,
}

impl StreamView {
    /// The loudest the sound of a stream plays, in percent: twice as it
    /// was sent, as for a member's voice.
    pub const VOLUME_MAX: i32 = 200;

    pub const fn name(&self) -> StreamName {
        (self.owner, self.source)
    }
}

/// The numbers of a stream as it arrives, ready to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamStats {
    pub fps: u32,
    /// "8.2 Mbps", "3 ms", "0.0 %", "2.1 ms", "24 ms".
    pub bitrate: String,
    pub jitter: String,
    pub loss: String,
    pub decode: String,
    pub rtt: String,
    /// How the pictures keep time with the sound of the stream: "+3 ms"
    /// for pictures that come 3 ms after their sound, "-12 ms" for ones
    /// that come before it. Empty for a stream whose pictures follow no
    /// sound (it has none, it is muted, nothing is played): the card then
    /// has no such row.
    pub sync: String,
    /// What is known of recent freezes: "2 freezes in the last 5 min". Empty
    /// when there were none.
    pub freezes: String,
}
