//! What is asked for about what the plugins of a party run in its voice
//! channels.
//!
//! Each command names what it is about, party included: what comes to the
//! front between a press and its command changes nothing of it. "End for
//! everybody" in the question is
//! [`Command::AcceptPrompt`](super::Command::AcceptPrompt), as in every small
//! dialog.

use crate::model::{ActivityRef, PartyId, RoomId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActivityCommand {
    /// Open the menu "Activities" of the voice channel the user is in.
    OpenMenu,
    /// Start the activity of a plugin in a voice channel.
    Start {
        party: PartyId,
        room: RoomId,
        /// By its id.
        plugin: String,
    },
    /// Open the menu of the line of an activity.
    OpenLineMenu(ActivityRef),
    /// End an activity for everybody. It asks before where others are in the
    /// channel, but for one that may play sound.
    End(ActivityRef),
}
