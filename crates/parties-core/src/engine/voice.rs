//! What the sessions settle among each other: which of them has the
//! microphone, where the user is on the way to, and how they muted
//! themselves.

use std::sync::MutexGuard;

use super::{Arc, Engine, EngineState, SessionId, Shared, lock};
use crate::voice::flags::{PressNumber, UserFlags};
use crate::voice::microphone::{Microphone, Press};

impl Shared {
    /// Says in the state what became of the microphone. Called with its lock
    /// held, so that the state follows the order of what happened.
    pub(super) fn publish_microphone(&self, microphone: &MutexGuard<'_, Microphone>) {
        self.update_state(|state| {
            state.microphone = microphone.owner();
            state.on_the_way = microphone.on_the_way_to();
            state.over = microphone.over();
        });
        self.audio.on_the_way(microphone.way());
    }

    /// Changes the state of the engine; who reads it hears of a change only.
    fn update_state(&self, update: impl FnOnce(&mut EngineState)) {
        self.state.send_if_modified(|state| {
            let mut now = EngineState::clone(state);
            update(&mut now);
            let changed = **state != now;
            if changed {
                *state = Arc::new(now);
            }
            changed
        });
    }

    fn with_microphone<T>(&self, work: impl FnOnce(&mut Microphone) -> T) -> T {
        let mut microphone = lock(&self.microphone);
        let done = work(&mut microphone);
        self.publish_microphone(&microphone);
        done
    }

    /// The session that has the microphone.
    pub(crate) fn microphone_owner(&self) -> Option<SessionId> {
        self.state.borrow().microphone
    }

    /// The user asks a session for a voice room, or, not `into_room`, to be
    /// in none: from now on this press counts, on every session.
    pub(crate) fn voice_pressed(&self, id: SessionId, into_room: bool) -> Press {
        self.with_microphone(|microphone| microphone.pressed(id, into_room))
    }

    /// A session took a press, or never will.
    pub(crate) fn voice_arrived(&self, id: SessionId, press: Press) {
        self.with_microphone(|microphone| microphone.arrived(id, press));
    }

    /// A session knows what became of its presses up to `press`.
    pub(crate) fn voice_settled(&self, id: SessionId, press: Press) {
        self.with_microphone(|microphone| microphone.settled(id, press));
    }

    /// Whether the user pressed something on another session after `press`
    /// on this one.
    pub(crate) fn voice_overtaken(&self, id: SessionId, press: Press) -> bool {
        lock(&self.microphone).is_overtaken(id, press)
    }

    /// A session is in the voice room `press` led to: it takes the
    /// microphone, and the sessions of other servers leave their rooms.
    /// `false` when the user is elsewhere since: it is this one that leaves.
    pub(crate) fn voice_joined(&self, id: SessionId, room: u64, press: Press) -> bool {
        self.with_microphone(|microphone| {
            let joined = microphone.joined(id, press);
            if joined {
                self.audio.entered((id, room), press);
            }
            joined
        })
    }

    /// A session is in no voice room any more.
    pub(crate) fn voice_left(&self, id: SessionId) {
        self.with_microphone(|microphone| {
            microphone.left(id);
            self.audio.left(id);
        });
    }

    fn with_flags<T>(&self, work: impl FnOnce(&mut UserFlags) -> T) -> T {
        let mut flags = lock(&self.flags);
        let done = work(&mut flags);
        self.update_state(|state| {
            state.muted = flags.muted();
            state.deafened = flags.deafened();
        });
        done
    }

    /// The user presses mute or deafen: the number says which press is the
    /// later one, whenever the sessions come to them. What it turns on is on
    /// when this returns.
    pub(crate) fn flags_pressed(&self, muted: Option<bool>, deafened: Option<bool>) -> PressNumber {
        self.with_flags(|flags| flags.pressed(muted, deafened))
    }

    /// The last press of mute or deafen, whether its session has come to it or
    /// not.
    pub(crate) fn last_flags_press(&self) -> PressNumber {
        lock(&self.flags).last_press()
    }

    /// A session comes to a press of mute or deafen, which is for every
    /// session. Returns whether it turns a flag off that no later press has
    /// set: whoever hears so says what became of the press.
    pub(crate) fn take_flags_press(
        &self,
        id: SessionId,
        number: PressNumber,
        muted: Option<bool>,
        deafened: Option<bool>,
    ) -> bool {
        self.with_flags(|flags| flags.take(id, number, muted, deafened))
    }

    /// A press stands: the server carried it out, is not asked, or did not
    /// answer.
    pub(crate) fn settle_flags(&self, number: PressNumber) {
        self.with_flags(|flags| flags.settle(number));
    }

    /// The presses of a session stand: its connection is over.
    pub(crate) fn settle_flags_of(&self, id: SessionId) {
        self.with_flags(|flags| flags.settle_all_of(id));
    }

    /// The server refused a press, or it was not sent in time: the flags are
    /// what is left without it.
    pub(crate) fn take_flags_back(&self, number: PressNumber) {
        self.with_flags(|flags| flags.take_back(number));
    }
}

impl Engine {
    /// Gives the microphone to one session, or to none. Returns whether
    /// the session exists; the owner stays as it was when it does not.
    ///
    /// A session gets the microphone by itself when it joins a voice
    /// room, so most callers never call this. What it is for:
    ///
    /// - `None` puts the voice on hold: the session that had the
    ///   microphone stays in its room, sends nothing and plays nothing,
    ///   until the microphone is given back to it.
    /// - `Some` gives it to a session that is in no room yet, or back to
    ///   one on hold. The user is in one voice room at a time: any other
    ///   session that is in a room leaves it.
    pub fn set_microphone_owner(&self, owner: Option<SessionId>) -> bool {
        // The registry lock keeps a session from ending in between.
        let registry = lock(&self.shared.registry);
        if owner.is_some_and(|id| !registry.sessions.contains_key(&id)) {
            return false;
        }
        let mut microphone = lock(&self.shared.microphone);
        microphone.claim(owner);
        self.shared.publish_microphone(&microphone);
        true
    }

    /// The session that has the microphone.
    #[must_use]
    pub fn microphone_owner(&self) -> Option<SessionId> {
        self.shared.microphone_owner()
    }

    /// What the tests of a session make its task with.
    #[cfg(test)]
    pub(crate) fn shared(&self) -> Arc<Shared> {
        Arc::clone(&self.shared)
    }
}
