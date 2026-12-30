//! What a server says about itself before anybody has signed in.

use parties_proto::bytes::Bytes;
use parties_proto::limits::MAX_CONTROL_FRAME_LEN_PRE_AUTH;
use parties_proto::prost::Message;
use parties_proto::v2::{Hello, HelloAck, JoinRequirements, ServerHandshake};
use parties_proto::version::{FEATURES, PROTOCOL_MINOR, negotiate_features, negotiate_minor};
use thiserror::Error;

/// What a server says about itself in `HelloAck`: its display name, what a
/// new identity needs to become a member, and which features it offers. All
/// are settings of the server, so the caller passes them to every handshake.
#[derive(Clone, Debug, PartialEq)]
pub struct ServerInfo {
    server_name: String,
    join: JoinRequirements,
    features: Vec<&'static str>,
}

/// The server name and the join requirements are too long to be announced:
/// `HelloAck` would not fit the frame limit before authentication.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("HelloAck would have {len} bytes, more than the {max} of a frame before authentication")]
pub struct ServerInfoTooLong {
    /// The length `HelloAck` would have, in bytes.
    pub len: usize,
    /// The frame limit before authentication.
    pub max: usize,
}

impl ServerInfo {
    /// What the server announces. `server_name` is empty when the name is
    /// hidden. Every feature this version knows is offered.
    ///
    /// # Errors
    ///
    /// [`ServerInfoTooLong`] when a `HelloAck` with these values could not
    /// be sent. A value of this type always can.
    pub fn new(
        server_name: impl Into<String>,
        join: JoinRequirements,
    ) -> Result<Self, ServerInfoTooLong> {
        let info = Self {
            server_name: server_name.into(),
            join,
            features: FEATURES.to_vec(),
        };
        // The longest `HelloAck` these values can end up in: every feature
        // is what a negotiation yields at most.
        let hello = Hello {
            protocol_minor: u32::MAX,
            features: FEATURES.iter().map(|&name| name.to_owned()).collect(),
            ..Hello::default()
        };
        let len = ServerHandshake::from(info.hello_ack(&hello, &[0; 32], &[0; 64])).encoded_len();
        if len > MAX_CONTROL_FRAME_LEN_PRE_AUTH {
            return Err(ServerInfoTooLong {
                len,
                max: MAX_CONTROL_FRAME_LEN_PRE_AUTH,
            });
        }
        Ok(info)
    }

    /// The same without one of the features, which the server is set up not
    /// to have.
    #[must_use]
    pub fn without_feature(mut self, feature: &str) -> Self {
        self.features.retain(|&offered| offered != feature);
        self
    }

    /// The display name of the server; empty when it is hidden.
    #[must_use]
    pub fn server_name(&self) -> &str {
        &self.server_name
    }

    /// What a new identity needs to become a member.
    #[must_use]
    pub const fn join(&self) -> &JoinRequirements {
        &self.join
    }

    /// The answer to `hello`.
    pub(super) fn hello_ack(
        &self,
        hello: &Hello,
        identity: &[u8; 32],
        proof: &[u8; 64],
    ) -> HelloAck {
        HelloAck {
            protocol_minor: negotiate_minor(hello.protocol_minor, PROTOCOL_MINOR),
            features: negotiate_features(&self.features, &hello.features)
                .into_iter()
                .map(str::to_owned)
                .collect(),
            server_identity: Bytes::copy_from_slice(identity),
            server_proof: Bytes::copy_from_slice(proof),
            join: Some(self.join.clone()),
            server_name: self.server_name.clone(),
        }
    }
}
