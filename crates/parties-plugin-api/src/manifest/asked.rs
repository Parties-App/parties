//! What a plugin asks for, one thing at a time and in writing: as the owner
//! of a party approves it, and as a server keeps it. Nobody reads it back: what
//! it means goes to a client in fields ([`super::Manifest::abilities`]).

use core::fmt;

use super::Capability;
use crate::network::NetworkRule;

/// One thing a plugin asks for. It is written as in the manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Something that is asked for or not.
    For(Capability),
    /// More files than a plugin may keep without asking: so many mebibytes.
    Disk(u32),
    /// A place in the network.
    Network(NetworkRule),
}

/// How a capability that is no place in the network is written here. In a
/// manifest nobody asks for commands with a word.
const fn word(capability: Capability) -> &'static str {
    match capability {
        Capability::VoicePlay => "voice-play",
        Capability::VoiceListen => "voice-listen",
        Capability::ChatPost => "chat-post",
        Capability::ChatRead => "chat-read",
        Capability::Commands => "commands",
    }
}

impl fmt::Display for Asked {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::For(capability) => formatter.write_str(word(*capability)),
            Self::Disk(mebibytes) => write!(formatter, "disk-mb {mebibytes}"),
            Self::Network(rule) => write!(formatter, "network {rule}"),
        }
    }
}
