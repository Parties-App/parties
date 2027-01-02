//! A bell everybody in the room can ring, once in three seconds. It counts how
//! often, and knows who was the last.

mod page;
mod server;
#[cfg(test)]
mod tests;

use parties_plugin::text::Timed;
use parties_plugin::{MemberId, Talk};
use serde::{Deserialize, Serialize};

/// What the parts say to each other.
pub struct BellTalk;

impl Talk for BellTalk {
    type FromPage = Ring;
    type FromServer = Bell;
}

/// Somebody presses the button.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Ring;

/// All there is to know about the bell.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Bell {
    pub rung: u64,
    pub last: Option<MemberId>,
    /// While it still swings. Nobody can ring it then.
    pub swings: Option<Timed>,
}

parties_plugin::plugin! { server: server::Server, client: page::Page }
