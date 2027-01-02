//! What the window remembers of the user's presses about their voice room.

use super::super::source::SessionKey;

/// A press that asked for a voice room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomPress {
    /// The join it became carries the number, and so does its end: the end of
    /// one the user took back by another press is not taken for that of the
    /// last.
    pub number: u32,
    pub session: SessionKey,
    pub room: u64,
}

/// The presses for a voice room: the number of the last, and the room it asked
/// for until that is answered or the user wants none. The engine names the
/// session the user is on the way to a room of
/// ([`Sources::on_the_way`](super::super::source::Sources)), and only the
/// window knows which of its rooms they pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomPresses {
    last: u32,
    ahead: Option<RoomPress>,
    /// The room the user left, until the party takes them out of it.
    left: Option<(SessionKey, u64)>,
}

impl RoomPresses {
    /// The press the user waits for the end of.
    pub const fn ahead(self) -> Option<RoomPress> {
        self.ahead
    }

    /// Whether the user is on the way out of `room`, where the party has them still.
    pub fn leaves(self, session: SessionKey, room: u64) -> bool {
        self.left == Some((session, room))
    }

    /// The room of `session` the user wants to be in, where the party has them in
    /// `own`. It names that one also while they are on the way elsewhere.
    pub fn heads_for(self, session: SessionKey, own: Option<u64>) -> Option<u64> {
        match self.ahead {
            Some(ahead) => (ahead.session == session).then_some(ahead.room),
            None => own.filter(|own| !self.leaves(session, *own)),
        }
    }

    /// The user asks for a room: the number the join goes by.
    pub fn into_room(&mut self, session: SessionKey, room: u64) -> u32 {
        self.last = self.last.wrapping_add(1);
        self.left = None;
        self.ahead = Some(RoomPress {
            number: self.last,
            session,
            room,
        });
        self.last
    }

    /// The user wants to be in no room. The party has them in `own` until it
    /// answers.
    pub const fn out(&mut self, own: Option<(SessionKey, u64)>) {
        self.ahead = None;
        self.left = own;
    }

    /// The party does not take the user out of the room they left.
    pub const fn stays(&mut self) {
        self.left = None;
    }

    /// Forgets the room the user left once the party has them elsewhere: `is_in` says
    /// whether they are in a room still.
    pub fn follow(&mut self, is_in: impl Fn(SessionKey, u64) -> bool) {
        self.left = self.left.filter(|(session, room)| is_in(*session, *room));
    }

    /// The join with `number` ended, or was never made.
    pub fn ended(&mut self, number: u32) {
        self.ahead = self.ahead.filter(|ahead| ahead.number != number);
    }
}
