//! What is asked for about what the plugins of a party run in its voice
//! channels.
//!
//! Each command names what it is about, party included, or the page by its
//! number: what comes to the front between a press and its command changes
//! nothing of it. "End for
//! everybody" in the question is
//! [`Command::AcceptPrompt`](super::Command::AcceptPrompt), as in every small
//! dialog.

use parties_plugin_api::page::Action;

use crate::model::{ActivityRef, PageNumber, PartyId, RoomId};

#[derive(Clone, Debug, PartialEq)]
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
    /// Open the page of an activity of the party in front, by way of its voice
    /// channel where the user is not in it. One that is open comes back into the
    /// middle of the room. It asks before where the user did not say yes to the
    /// plugin and its maker; "Open" in that question is
    /// [`Command::AcceptPrompt`](super::Command::AcceptPrompt).
    Open(ActivityRef),
    /// Open the menu in the bar of a page, which a narrow one has.
    OpenPageMenu(PageNumber),
    /// Close a page for the user alone.
    Close(PageNumber),
    /// Open a page that is over once more: "Try again", "Open again", "Open it".
    /// `anyway`: although Parties ended while it had it.
    OpenAgain { page: PageNumber, anyway: bool },
    /// Something the user did on a page that is open.
    Act { page: PageNumber, action: Action },
}
