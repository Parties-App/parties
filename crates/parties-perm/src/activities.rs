//! The activities of plugins in a channel
//! (`docs/architecture/21-plugins.md` section 8).
//!
//! The server enforces these, and the client asks them before anything is
//! sent: who starts one ([`check_start_activity`]) and who ends it
//! ([`check_end_activity`]).

use crate::denied::Denied;
use crate::gate::require;
use crate::permissions::Permissions;

/// What taking part in anything of a plugin needs in a channel.
#[must_use]
pub const fn takes_part(in_voice_channel: bool) -> Permissions {
    let needed = Permissions::VIEW_CHANNEL.union(Permissions::USE_ACTIVITIES);
    if in_voice_channel {
        needed.union(Permissions::CONNECT)
    } else {
        needed
    }
}

/// Whether the sound a member plays beside their voice is heard in a channel
/// where they hold `held`. `muted`: a moderator muted them.
#[must_use]
pub const fn plays_aux_audio(held: Permissions, muted: bool) -> bool {
    held.contains(Permissions::USE_AUX_AUDIO) && !muted
}

/// Who starts an activity in a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Starter {
    /// What they hold in the channel.
    pub held: Permissions,
    /// They are in it with one of their devices.
    pub is_in_room: bool,
    /// A moderator muted them.
    pub is_muted: bool,
}

/// What is started, and where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Starting {
    /// The channel is a voice channel.
    pub in_voice_channel: bool,
    /// Its plugin may play sound.
    pub plays_sound: bool,
}

/// Why a member does not start an activity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StartRefusal {
    /// A permission is missing.
    Denied(Denied),
    /// It plays sound, and they are not in the voice channel.
    NotInRoom,
    /// It plays sound, and a moderator muted them.
    Muted,
}

impl From<Denied> for StartRefusal {
    fn from(denied: Denied) -> Self {
        Self::Denied(denied)
    }
}

/// May somebody start an activity? Whoever starts one that plays sound in a
/// voice channel brings that sound into it. When several refusals apply it
/// names the first in the order of [`StartRefusal`].
pub fn check_start_activity(who: Starter, what: Starting) -> Result<(), StartRefusal> {
    require(who.held, takes_part(what.in_voice_channel))?;
    if !what.plays_sound || !what.in_voice_channel {
        return Ok(());
    }
    require(who.held, Permissions::USE_AUX_AUDIO)?;
    if !who.is_in_room {
        return Err(StartRefusal::NotInRoom);
    }
    if !plays_aux_audio(who.held, who.is_muted) {
        return Err(StartRefusal::Muted);
    }
    Ok(())
}

/// The rights that end an activity somebody else started: `held` is what one
/// holds in its channel, `plays_sound` whether its plugin may play sound.
pub const fn manages_activity(held: Permissions, plays_sound: bool) -> Result<(), Denied> {
    if plays_sound && held.contains(Permissions::MUTE_MEMBERS) {
        return Ok(());
    }
    require(held, Permissions::MANAGE_CHANNELS)
}

/// May somebody end an activity? `is_own`: they started it.
pub const fn check_end_activity(
    held: Permissions,
    is_own: bool,
    plays_sound: bool,
) -> Result<(), Denied> {
    if is_own {
        return Ok(());
    }
    manages_activity(held, plays_sound)
}
