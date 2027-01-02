//! Why the handshake of a connection failed on the server.

use parties_identity::{KeyError, PublicKey};
use parties_proto::codes::CloseCode;
use parties_proto::frame::FrameError;
use thiserror::Error;

use crate::close::ConnectionLost;
use crate::handshake::{ExporterUnavailable, Interrupted, ProtocolViolation, Refusal};

/// Why a login does not verify. The client is told `BAD_SIGNATURE` in every
/// case: a verifier does not say which check failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum LoginError {
    /// `Authenticate` names no key.
    #[error("the login names no key")]
    MissingKey,
    /// The key is a hardware-backed WebAuthn key. Verifying those is not
    /// part of this pass
    /// (`docs/architecture/13-profiles-access-and-hardware-keys.md`
    /// section 6).
    #[error("hardware keys are not supported")]
    HardwareKeyUnsupported,
    /// The key has an algorithm this version does not know.
    #[error("unknown key algorithm {0}")]
    UnknownKeyAlgorithm(i32),
    /// The key is not a usable Ed25519 public key.
    #[error("the key is not valid: {0}")]
    InvalidKey(KeyError),
    /// The signature does not have 64 bytes.
    #[error("the signature does not have 64 bytes")]
    MalformedSignature,
    /// The signature was made by another key, for another server or for
    /// another connection.
    #[error("the signature does not verify")]
    InvalidSignature,
}

/// Why the handshake of a connection failed. The connection is closed, with
/// [`ServerHandshakeError::close_code`] where the server closed it.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ServerHandshakeError {
    /// The TLS handshake failed: the client turned the server's key down,
    /// speaks another major version, or went away.
    #[error("the connection was not established: {0}")]
    NotEstablished(ConnectionLost),
    /// The connection did not authenticate within the deadline.
    #[error("the connection did not authenticate within the deadline")]
    Deadline,
    /// The client broke the handshake.
    #[error("protocol violation: {0}")]
    Violation(#[from] ProtocolViolation),
    /// The client speaks a protocol minor version below the one this server
    /// serves; it was told `UNSUPPORTED_VERSION` in answer to its `Hello`.
    #[error("the client speaks protocol minor version {client_minor}, which is not served")]
    UnsupportedVersion {
        /// The minor version in the client's `Hello`.
        client_minor: u32,
    },
    /// The login did not verify; the client was told `BAD_SIGNATURE`.
    #[error("the login does not verify: {0}")]
    BadLogin(LoginError),
    /// The policy refused the login, for the last time on this connection.
    #[error("the login was refused: {refusal}")]
    Refused {
        /// What the client was told.
        refusal: Refusal,
        /// The key that signed in.
        user_key: PublicKey,
        /// How many attempts the connection made.
        attempts: u32,
    },
    /// The admitted client did not read `AuthResult` and the state snapshot
    /// in time.
    #[error("the client did not read the state snapshot in time")]
    SlowConsumer,
    /// A defect on this end: the channel binding could not be derived.
    #[error(transparent)]
    Exporter(#[from] ExporterUnavailable),
    /// A defect on this end: a handshake message did not fit its frame.
    #[error("a handshake message does not fit its frame: {0}")]
    MessageTooLong(FrameError),
    /// The connection was lost.
    #[error(transparent)]
    Connection(ConnectionLost),
}

impl ServerHandshakeError {
    /// The code the server closed the connection with. `None` when the
    /// client went away first, and for a defect on this end, where dropping
    /// the connection closes it with `NORMAL`.
    #[must_use]
    pub const fn close_code(&self) -> Option<CloseCode> {
        match self {
            Self::Deadline => Some(CloseCode::AuthTimeout),
            Self::Violation(_) => Some(CloseCode::ProtocolViolation),
            Self::UnsupportedVersion { .. } | Self::BadLogin(_) | Self::Refused { .. } => {
                Some(CloseCode::AuthFailed)
            }
            Self::SlowConsumer => Some(CloseCode::SlowConsumer),
            Self::NotEstablished(_)
            | Self::Exporter(_)
            | Self::MessageTooLong(_)
            | Self::Connection(_) => None,
        }
    }

    /// Whether this is a failed authentication, which counts against the
    /// source address (`docs/architecture/04-connection-security.md`
    /// section 6.1): a login that does not verify, and a refusal that says
    /// the peer is not who or what the server lets in
    /// ([`Refusal::is_failed_authentication`]). A refusal for a state of
    /// the server ("full", "too many sessions") is none: the next peer
    /// behind the same address has done nothing wrong.
    #[must_use]
    pub const fn is_failed_authentication(&self) -> bool {
        match self {
            Self::BadLogin(_) => true,
            Self::Refused { refusal, .. } => refusal.is_failed_authentication(),
            _ => false,
        }
    }

    /// Whether a login was made and turned down, for whatever reason: one
    /// that does not verify, or one the policy refused. The network part
    /// counts these apart from handshakes that were given up.
    #[must_use]
    pub const fn is_refused_login(&self) -> bool {
        matches!(self, Self::BadLogin(_) | Self::Refused { .. })
    }
}

impl From<Interrupted> for ServerHandshakeError {
    fn from(interrupted: Interrupted) -> Self {
        match interrupted {
            Interrupted::Violation(violation) => Self::Violation(violation),
            Interrupted::Connection(lost) => Self::Connection(lost),
            Interrupted::TooLong(error) => Self::MessageTooLong(error),
        }
    }
}
