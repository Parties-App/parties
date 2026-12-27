//! How a phone hears a voice room: what the engine is told of it.

/// The rule is the engine's
/// ([`AudioControl::hear_the_room_on`](parties_core::AudioControl::hear_the_room_on)).
/// A computer, whose devices are of no kind, does nothing about any of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomSound {
    /// The user chose the device with this identifier for their stay in the
    /// room.
    On(String),
    /// They opened a stream to watch it, or went from one to another.
    StreamOpened,
    /// They left the stream, or it ended.
    StreamClosed,
}
