//! What the window remembers of how a phone is heard: the ways its menu showed
//! first, and the stream the engine was told of.

use parties_core::ShareKind as VideoKind;

use super::super::effect::RoomSound;
use super::super::source::SessionKey;
use crate::model::SoundWay;

/// See the module documentation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoundView {
    /// The devices of the menu as it opened, in their order.
    opened_with: Vec<String>,
    pub watched: WatchedStream,
}

impl SoundView {
    /// The menu opens, and shows `ways`.
    pub fn menu_opens(&mut self, ways: &[SoundWay]) {
        self.opened_with = ways.iter().map(|way| way.device.clone()).collect();
    }

    /// The place of a device in the menu as it opened last.
    pub fn place(&self, device: &str) -> Option<usize> {
        self.opened_with.iter().position(|known| known == device)
    }

    /// The device was not there when the menu opened last.
    pub fn is_new(&self, device: &str) -> bool {
        !self.opened_with.is_empty() && self.place(device).is_none()
    }
}

/// A stream of somebody else that the user watches: by who shares it and what
/// it is, and not by its track, which may be another one after a hiccup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watched {
    pub session: SessionKey,
    pub owner: u64,
    pub kind: VideoKind,
}

/// Turns the stream on show into what the user did about it, for the engine:
/// a phone at the ear is heard on its loudspeaker while they watch.
///
/// Only the user puts a stream on show, so one that is there and was not is
/// one they opened, or another than before. One that is gone was left, or it
/// ended, unless the connection of its session is lost and comes back by
/// itself: that is neither, and nothing is said until it is back. A client
/// that is back watches nothing by itself, so the watching is over then.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WatchedStream {
    #[default]
    Nothing,
    Watching(Watched),
    /// It went with the connection of this session.
    BrokenOff(SessionKey),
}

impl WatchedStream {
    /// The user watches `now`; `comes_back` says of a session that its
    /// connection is lost and comes back by itself. What the engine is told.
    pub fn follow(
        &mut self,
        now: Option<Watched>,
        comes_back: impl Fn(SessionKey) -> bool,
    ) -> Option<RoomSound> {
        let (next, told) = match (*self, now) {
            (Self::Watching(before), Some(now)) if before == now => return None,
            (_, Some(now)) => (Self::Watching(now), Some(RoomSound::StreamOpened)),
            (Self::Nothing, None) => return None,
            (Self::Watching(Watched { session, .. }) | Self::BrokenOff(session), None) => {
                if comes_back(session) {
                    (Self::BrokenOff(session), None)
                } else {
                    (Self::Nothing, Some(RoomSound::StreamClosed))
                }
            }
        };
        *self = next;
        told
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIGHT: SessionKey = SessionKey(1);

    fn stream(owner: u64) -> Option<Watched> {
        Some(Watched {
            session: NIGHT,
            owner,
            kind: VideoKind::Screen,
        })
    }

    #[test]
    fn a_stream_that_comes_on_show_was_opened_and_one_that_goes_was_closed() {
        let mut watched = WatchedStream::default();
        let mut follow = |now| watched.follow(now, |_| false);
        assert_eq!(follow(None), None);
        assert_eq!(follow(stream(1)), Some(RoomSound::StreamOpened));
        assert_eq!(follow(stream(1)), None, "it goes on");
        assert_eq!(follow(stream(2)), Some(RoomSound::StreamOpened));
        assert_eq!(follow(None), Some(RoomSound::StreamClosed));
        assert_eq!(follow(None), None);
    }

    #[test]
    fn a_lost_connection_is_neither_an_end_nor_an_opening() {
        let mut watched = WatchedStream::default();
        watched.follow(stream(1), |_| false);
        // The stream is gone with the connection, for as long as that takes.
        for _ in 0..3 {
            assert_eq!(watched.follow(None, |session| session == NIGHT), None);
        }
        // It is back, and nothing is watched: that is over now.
        let told = watched.follow(None, |_| false);
        assert_eq!(told, Some(RoomSound::StreamClosed));

        // Or it is opened again before anybody looked: by the user.
        watched.follow(stream(1), |_| false);
        watched.follow(None, |_| true);
        let told = watched.follow(stream(1), |_| false);
        assert_eq!(told, Some(RoomSound::StreamOpened));
    }
}
