//! What the user turns off themselves: their microphone and their sound.
//! And what the window shows of these two flags.

use super::super::effect::Effect;
use super::super::source::Sources;
use super::super::view::ViewState;
use super::voice;

/// The two flags of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    Mute,
    Deafen,
}

/// What one of them is, as the user pressed it or as the engine has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlagSet {
    pub flag: Flag,
    pub on: bool,
}

impl FlagSet {
    /// What an effect sets, if it is a press of mute or deafen.
    pub const fn of(effect: &Effect) -> Option<Self> {
        let (flag, on) = match effect {
            Effect::SetMuted { muted, .. } => (Flag::Mute, *muted),
            Effect::SetDeafened { deafened, .. } => (Flag::Deafen, *deafened),
            _ => return None,
        };
        Some(Self { flag, on })
    }

    /// Shows it in every party: the flags are the user's, whichever session
    /// the press went to.
    pub fn show(self, sources: &mut Sources) {
        for session in &mut sources.sessions {
            let voice = &mut session.data.voice;
            match self.flag {
                Flag::Mute => voice.muted = self.on,
                Flag::Deafen => voice.deafened = self.on,
            }
        }
    }
}

/// Mutes the user, or lifts the mute that is there.
pub fn toggle(view: &ViewState, sources: &Sources) -> Vec<Effect> {
    voice(view, sources)
        .map(|(_, session)| set(view, sources, !session.data.voice.muted))
        .unwrap_or_default()
}

/// Mutes the user, or lifts their mute.
pub fn set(view: &ViewState, sources: &Sources, muted: bool) -> Vec<Effect> {
    let Some((party, session)) = voice(view, sources) else {
        return Vec::new();
    };
    // A moderator muted the user: the button is off, and so is the hotkey,
    // until they take it back.
    if session.data.own().server_muted {
        return Vec::new();
    }
    let mut effects = vec![Effect::SetMuted {
        session: session.key,
        party,
        muted,
    }];
    // Speaking while deafened makes no sense: unmuting turns the sound back
    // on.
    if !muted && session.data.voice.deafened {
        effects.push(Effect::SetDeafened {
            session: session.key,
            party,
            deafened: false,
        });
    }
    effects
}

/// Turns the user's sound off, or on again, unless a moderator holds it off.
pub fn toggle_sound(view: &ViewState, sources: &Sources) -> Vec<Effect> {
    match voice(view, sources) {
        Some((party, session)) if !session.data.own().server_deafened => {
            vec![Effect::SetDeafened {
                session: session.key,
                party,
                deafened: !session.data.voice.deafened,
            }]
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::source::SessionKey;
    use super::super::super::testing::{NOW, one_party, party_data, sources};
    use super::super::{route, write_through};
    use super::*;
    use crate::commands::Command;

    #[test]
    fn a_press_is_shown_in_every_party() {
        let mut sources = sources(vec![
            (1, "Night Shift", Some(party_data("Night Shift"))),
            (2, "Cinema Sunday", Some(party_data("Cinema Sunday"))),
        ]);
        let mut view = ViewState::new(true, "Mila");
        view.front = Some(1);
        for (command, flags) in [
            (Command::ToggleMute, (true, false)),
            (Command::ToggleDeafen, (true, true)),
            // Unmuting turns the sound back on.
            (Command::ToggleMute, (false, false)),
        ] {
            let effects = route(&mut view, &sources, command, NOW);
            write_through(&mut sources, &effects);
            for session in &sources.sessions {
                let voice = &session.data.voice;
                assert_eq!((voice.muted, voice.deafened), flags);
            }
        }
    }

    #[test]
    fn a_mute_that_is_set_does_not_depend_on_the_one_that_is_there() {
        let mut sources = one_party();
        let mut view = ViewState::new(true, "Mila");
        view.front = Some(1);
        for there in [false, true] {
            sources.sessions[0].data.voice.muted = there;
            for muted in [false, true] {
                assert_eq!(
                    route(&mut view, &sources, Command::SetMuted(muted), NOW),
                    [Effect::SetMuted {
                        session: SessionKey(1),
                        party: 1,
                        muted
                    }]
                );
            }
        }
    }
}
