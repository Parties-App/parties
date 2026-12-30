//! What a plugin asks for, one thing at a time and in writing: as the owner
//! of a party approves it, and as a server keeps it and sends it.

use core::fmt;
use core::str::FromStr;

use super::{Capabilities, Capability};
use crate::network::{NetworkRule, NetworkRuleError};

/// What stands before an entry of `network`.
const NETWORK: &str = "network ";

/// One thing a plugin asks for.
///
/// It is written as in the manifest, and read back from it:
///
/// ```
/// use parties_plugin_api::manifest::{Asked, Capability};
///
/// let asked: Asked = "network tcp://irc.example.org:6697".parse()?;
/// assert_eq!(asked.to_string(), "network tcp://irc.example.org:6697");
/// assert_eq!("chat-read".parse(), Ok(Asked::For(Capability::ChatRead)));
/// # Ok::<(), parties_plugin_api::manifest::AskedError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Something that is asked for or not.
    For(Capability),
    /// A place in the network.
    Network(NetworkRule),
}

/// Why a text is nothing a plugin asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AskedError {
    /// This version knows no such capability.
    #[error("no capability this version knows")]
    Unknown,
    /// The place in the network is not written as it has to be.
    #[error(transparent)]
    Network(#[from] NetworkRuleError),
}

impl Capabilities {
    /// All it asks for.
    #[must_use]
    pub fn asked(&self) -> Vec<Asked> {
        let plain = Capability::ALL
            .into_iter()
            .filter(|&capability| self.has(capability));
        let network = self.network.iter().cloned().map(Asked::Network);
        plain.map(Asked::For).chain(network).collect()
    }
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
            Self::Network(rule) => write!(formatter, "{NETWORK}{rule}"),
        }
    }
}

impl FromStr for Asked {
    type Err = AskedError;

    fn from_str(text: &str) -> Result<Self, AskedError> {
        if let Some(rule) = text.strip_prefix(NETWORK) {
            return Ok(Self::Network(NetworkRule::parse(rule)?));
        }
        Capability::ALL
            .into_iter()
            .find(|&capability| word(capability) == text)
            .map(Self::For)
            .ok_or(AskedError::Unknown)
    }
}
