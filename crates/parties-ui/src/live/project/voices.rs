//! Whether a member is shown as muted or deafened: the one rule for every
//! list of the window.
//!
//! A member may have several sessions in voice: a computer and a phone, or one
//! whose client is gone without a goodbye, which the server keeps until it has
//! heard nothing for `parties_proto::limits::IDLE_TIMEOUT`, beside the one that
//! came back. Nothing tells a session like that from one that lives. So a
//! member is as open as the most open of their sessions, in whichever room
//! that one is: whoever is shown as muted is not heard, and in doubt a member
//! is shown as not muted.

use std::collections::BTreeMap;

use super::super::source::PartyData;

/// What a member does with their microphone and their sound, the most open
/// first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Voice {
    Open,
    Muted,
    /// They hear nobody, and send nothing either.
    Deafened,
}

impl Voice {
    const fn of(muted: bool, deafened: bool) -> Self {
        if deafened {
            Self::Deafened
        } else if muted {
            Self::Muted
        } else {
            Self::Open
        }
    }
}

/// The voices of a party, read once for all its rooms.
pub(super) struct Voices(BTreeMap<u64, Voice>);

impl Voices {
    pub(super) fn of(data: &PartyData) -> Self {
        let mut of_user = BTreeMap::new();
        for state in data.voice_states.values() {
            // The flags of this client's own session are the user's intent:
            // they are theirs before the server has said so.
            let own = state.session_id == data.server_session_id;
            let session = if own {
                Voice::of(data.voice.muted, data.voice.deafened)
            } else {
                Voice::of(state.self_muted, state.self_deafened)
            };
            let voice = of_user.entry(state.user_id).or_insert(session);
            *voice = session.min(*voice);
        }
        for (user, voice) in &mut of_user {
            // What a moderator turned off is off in every session.
            if let Some(member) = data.member(*user) {
                *voice = Voice::of(member.server_muted, member.server_deafened).max(*voice);
            }
        }
        Self(of_user)
    }

    /// Of a member without a session in voice there is nothing to say.
    pub(super) fn of_user(&self, user: u64) -> Voice {
        self.0.get(&user).copied().unwrap_or(Voice::Open)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{
        JONAS, LOBBY, ME, MY_SESSION, member, party_data, table, voice_state,
    };
    use super::*;

    const OPEN: (bool, bool) = (false, false);
    const MUTED: (bool, bool) = (true, false);
    const DEAFENED: (bool, bool) = (false, true);

    /// A party with a session in voice for each of these: its number, whose it
    /// is, its room, and its flags, muted and deafened.
    fn party(sessions: &[(u64, u64, u64, (bool, bool))]) -> PartyData {
        let mut data = party_data("Night Shift");
        let states = sessions.iter().map(|(id, user, room, flags)| {
            let mut state = voice_state(*id, *user, *room);
            (state.self_muted, state.self_deafened) = *flags;
            state
        });
        data.voice_states = table(states.collect(), |state| state.session_id);
        data
    }

    #[test]
    fn a_member_is_as_open_as_the_most_open_of_their_sessions() {
        for (flags, voice) in [
            ([OPEN, MUTED], Voice::Open),
            ([OPEN, DEAFENED], Voice::Open),
            ([MUTED, MUTED], Voice::Muted),
            ([MUTED, DEAFENED], Voice::Muted),
            ([DEAFENED, DEAFENED], Voice::Deafened),
        ] {
            for [first, second] in [flags, [flags[1], flags[0]]] {
                // In one room, or one of them in another.
                for room in [LOBBY, LOBBY + 1] {
                    let data = party(&[(71, JONAS, LOBBY, first), (72, JONAS, room, second)]);
                    assert_eq!(Voices::of(&data).of_user(JONAS), voice, "{flags:?}");
                }
            }
        }
    }

    /// The server may not have heard of them yet.
    #[test]
    fn of_the_own_session_the_flags_of_the_user_count() {
        let other = MY_SESSION - 1;
        for (theirs, voice) in [(OPEN, Voice::Open), (MUTED, Voice::Muted)] {
            let mut data = party(&[(other, ME, LOBBY, theirs), (MY_SESSION, ME, LOBBY, OPEN)]);
            data.voice.muted = true;
            assert_eq!(Voices::of(&data).of_user(ME), voice);
        }
        // Another session of the user says nothing about this one.
        let data = party(&[(other, ME, LOBBY, MUTED), (MY_SESSION, ME, LOBBY, DEAFENED)]);
        assert_eq!(Voices::of(&data).of_user(ME), Voice::Open);
    }

    #[test]
    fn a_moderator_closes_every_session() {
        let mut data = party(&[(71, JONAS, LOBBY, OPEN), (72, JONAS, LOBBY, OPEN)]);
        for (flags, voice) in [(MUTED, Voice::Muted), (DEAFENED, Voice::Deafened)] {
            let mut jonas = member(JONAS, "Jonas");
            (jonas.server_muted, jonas.server_deafened) = flags;
            data.members = table(vec![jonas], |member| member.user_id);
            assert_eq!(Voices::of(&data).of_user(JONAS), voice);
        }
    }
}
