//! Which streams the user watches, and what the window knows of each.
//!
//! They stay watched while the user looks elsewhere (a text channel, the
//! settings of the party, Home, a window in the tray): their sound goes on.
//! What is asked of the engine for them is said in
//! [`route::wishes`](super::super::route::wishes). How loud a stream is, and
//! whether the user muted it, is the engine's
//! ([`AudioData::streams`](super::super::source::AudioData::streams)).

use parties_core::ShareKind as VideoKind;

use crate::model::{Corner, has_room_beside};

/// A stream by who shares it and what it is: a member may share a screen
/// and a camera both, and each is a stream of its own
/// ([`PartyData::stream`](super::super::source::PartyData::stream)).
pub type StreamOf = (u64, VideoKind);

/// One stream the user watches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchedStream {
    /// Who shares it.
    pub owner: u64,
    /// What it is: their screen or their camera.
    pub kind: VideoKind,
    /// Its diagnostics card is open.
    pub diagnostics: bool,
    /// The user put the small picture of the owner's camera away. While it
    /// is away the camera is not received.
    pub camera_hidden: bool,
    /// The corner that picture rests in.
    pub camera_corner: Corner,
    /// The stream is in a window of its own: the main window draws no
    /// picture of it, and its pictures are taken whatever the main window
    /// shows.
    pub popped_out: bool,
}

impl WatchedStream {
    /// The stream `kind` of `owner` as it comes on the canvas.
    pub const fn new(owner: u64, kind: VideoKind, camera_corner: Corner) -> Self {
        Self {
            owner,
            kind,
            diagnostics: false,
            camera_hidden: false,
            camera_corner,
            popped_out: false,
        }
    }

    pub const fn shared(&self) -> StreamOf {
        (self.owner, self.kind)
    }
}

/// The streams the user watches, at most
/// [`MAX_WATCHED`](crate::model::MAX_WATCHED), in the order they were added.
/// One in a window of its own keeps its place among them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WatchedStreams {
    streams: Vec<WatchedStream>,
    /// The stream that fills the whole screen: one of the canvas.
    full_screen: Option<StreamOf>,
    /// Counts the canvases: every "Watch" makes one, and so does going back
    /// or forward to one.
    canvas: u64,
    /// Where the small picture of the camera of the next stream rests: the
    /// corner the user last let one go in.
    next_corner: Corner,
    /// The streams whose cells the window drew large enough for that picture.
    camera_cells: Vec<StreamOf>,
}

impl WatchedStreams {
    pub const fn is_empty(&self) -> bool {
        self.streams.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &WatchedStream> {
        self.streams.iter()
    }

    pub fn get(&self, stream: StreamOf) -> Option<&WatchedStream> {
        self.iter().find(|watched| watched.shared() == stream)
    }

    pub fn contains(&self, stream: StreamOf) -> bool {
        self.get(stream).is_some()
    }

    fn get_mut(&mut self, stream: StreamOf) -> Option<&mut WatchedStream> {
        let mut streams = self.streams.iter_mut();
        streams.find(|watched| watched.shared() == stream)
    }

    /// The streams the main window draws.
    pub fn on_canvas(&self) -> impl Iterator<Item = &WatchedStream> {
        self.iter().filter(|watched| !watched.popped_out)
    }

    pub fn has_canvas(&self) -> bool {
        self.on_canvas().next().is_some()
    }

    /// Whether the open card of `stream` is drawn with the room in view: not
    /// over one in a window of its own, nor under one that has the whole
    /// screen.
    pub fn has_card_in_view(&self, stream: &WatchedStream) -> bool {
        stream.diagnostics
            && !stream.popped_out
            && self
                .full_screen()
                .is_none_or(|full| full == stream.shared())
    }

    pub const fn full_screen(&self) -> Option<StreamOf> {
        self.full_screen
    }

    pub const fn canvas(&self) -> u64 {
        self.canvas
    }

    /// Puts `stream` in the place of all that is on the canvas; streams in
    /// windows of their own stay where they are, and one of them is not
    /// taken out of its window. What fills the screen gives it to the stream
    /// that comes.
    pub fn watch_only(&mut self, stream: StreamOf) {
        let alone = self.on_canvas().map(WatchedStream::shared);
        if alone.eq([stream]) || self.get(stream).is_some_and(|watched| watched.popped_out) {
            return;
        }
        let stays = |watched: &WatchedStream| watched.popped_out || watched.shared() == stream;
        let after = self.iter().filter(|watched| stays(watched)).count();
        if !self.contains(stream) && !has_room_beside(after) {
            return;
        }
        let filled = self.full_screen.is_some();
        self.retain(stays);
        self.begin_canvas();
        self.push(stream);
        self.full_screen = filled.then_some(stream);
    }

    /// Counts another canvas: the window goes to one of its history.
    pub fn begin_canvas(&mut self) {
        self.canvas += 1;
    }

    /// Adds `stream` at the end of the canvas. Nothing is added beyond the
    /// bound, and no stream twice.
    pub fn add(&mut self, stream: StreamOf) {
        if !self.has_canvas() {
            self.watch_only(stream);
        } else if has_room_beside(self.streams.len()) {
            self.push(stream);
        }
    }

    fn push(&mut self, stream: StreamOf) {
        if !self.contains(stream) {
            let (owner, kind) = stream;
            let watched = WatchedStream::new(owner, kind, self.next_corner);
            self.streams.push(watched);
        }
    }

    pub fn leave(&mut self, stream: StreamOf) {
        self.retain(|watched| watched.shared() != stream);
    }

    /// Leaves every stream of the canvas.
    pub fn clear_canvas(&mut self) {
        self.retain(|watched| watched.popped_out);
    }

    /// Takes the streams off the canvas for something that has it from now on.
    pub fn take_canvas(&mut self) -> Vec<WatchedStream> {
        let streams = self.on_canvas().copied().collect();
        self.clear_canvas();
        streams
    }

    /// Puts back what was [taken](Self::take_canvas), unless other streams have
    /// the canvas by now.
    pub fn put_back(&mut self, streams: Vec<WatchedStream>) {
        if streams.is_empty() || self.has_canvas() {
            return;
        }
        self.begin_canvas();
        for stream in streams {
            if has_room_beside(self.streams.len()) && !self.contains(stream.shared()) {
                self.streams.push(stream);
            }
        }
    }

    /// Leaves every stream, those in windows of their own too.
    pub fn clear(&mut self) {
        self.retain(|_| false);
    }

    /// Leaves the streams `stays` denies.
    pub fn retain(&mut self, stays: impl Fn(&WatchedStream) -> bool) {
        self.streams.retain(stays);
        self.full_screen = self.full_screen.filter(|stream| self.contains(*stream));
    }

    /// Gives the whole screen to a stream of the canvas. Any other changes
    /// nothing: the one that has the screen keeps it.
    pub fn fill_screen(&mut self, stream: StreamOf) {
        if self.on_canvas().any(|on| on.shared() == stream) {
            self.full_screen = Some(stream);
        }
    }

    /// No stream has the whole screen: the canvas is in the window.
    pub fn leave_screen(&mut self) {
        self.full_screen = None;
    }

    /// Moves `stream` to a window of its own, and no other: each stays where
    /// it is, on the canvas or in its window. The main window gives up what lay
    /// on the picture it no longer draws.
    pub fn pop_out(&mut self, stream: StreamOf) {
        let Some(watched) = self.get_mut(stream) else {
            return;
        };
        watched.popped_out = true;
        watched.diagnostics = false;
        self.full_screen = self.full_screen.filter(|full| *full != stream);
    }

    /// Brings `stream` back from its own window.
    pub fn bring_back(&mut self, stream: StreamOf) {
        if let Some(watched) = self.get_mut(stream) {
            watched.popped_out = false;
        }
    }

    /// Brings every stream back that is in a window of its own.
    pub fn bring_all_back(&mut self) {
        for watched in &mut self.streams {
            watched.popped_out = false;
        }
    }

    pub fn show_diagnostics(&mut self, stream: StreamOf, open: bool) {
        if let Some(watched) = self.get_mut(stream) {
            watched.diagnostics = open && !watched.popped_out;
        }
    }

    pub fn show_camera(&mut self, stream: StreamOf, shown: bool) {
        if let Some(watched) = self.get_mut(stream) {
            watched.camera_hidden = !shown;
        }
    }

    /// Where the small picture on `stream` was let go. The next stream
    /// begins with it there.
    pub fn move_camera(&mut self, stream: StreamOf, corner: Corner) {
        if let Some(watched) = self.get_mut(stream) {
            watched.camera_corner = corner;
            self.next_corner = corner;
        }
    }

    /// Takes which cells the window drew large enough for a camera.
    pub fn take_camera_cells(&mut self, cells: Vec<StreamOf>) {
        self.camera_cells = cells;
    }

    /// Whether the main window has room for the camera on `stream`. A stream
    /// that has the canvas or the screen for itself always has; beside
    /// others only once the window said so, for nothing is received that is
    /// not drawn.
    pub fn has_camera_room(&self, stream: StreamOf) -> bool {
        match self.full_screen {
            Some(full) => full == stream,
            None => {
                self.on_canvas().map(WatchedStream::shared).eq([stream])
                    || self.camera_cells.contains(&stream)
            }
        }
    }
}

#[cfg(test)]
mod tests;
