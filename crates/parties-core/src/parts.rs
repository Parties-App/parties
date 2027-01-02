//! What a client has of the plugins of its server
//! (`docs/architecture/21-plugins.md` section 7): the faces of those that run,
//! and the assets and the code of those somebody opens a page of.
//!
//! - **The face** ([`PluginFace`]) is in the state of the session
//!   ([`Plugins::faces`](crate::Plugins::faces)) as soon as the client has it:
//!   the icon, and the texts for the line of an activity, the commands and the
//!   messages.
//! - **The assets and the code** are fetched when a caller asks
//!   ([`SessionHandle::plugin_assets`](crate::SessionHandle::plugin_assets),
//!   [`SessionHandle::plugin_code`](crate::SessionHandle::plugin_code)). All who
//!   ask for the same at the same time wait for one fetch and get the same
//!   memory, and it goes with the last of them. Until then it is in use, and
//!   so many may be.
//!
//! A part is named by its SHA-512. It is looked for in the cache on disk
//! ([`crate::cache`]) and fetched only if it is not there; what a server sends
//! is held to the length and the hash the server named, then to every rule of a
//! package, and only then kept and given out.

mod face;
mod held;
mod slots;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use parties_plugin_api::limits::{MAX_ASSETS_LEN, MAX_CODE_LEN, MAX_FACE_LEN};
use parties_plugin_api::{Assets, Code, Face, PackageError};
use parties_proto::bytes::Bytes;
use thiserror::Error;
use tokio::sync::watch;

pub use self::face::{CommandText, PluginFace};
pub(crate) use self::held::PartMemory;
use self::slots::held;
pub(crate) use self::slots::{PartSlot, PartSlots, PartStore, SessionSlots};
use crate::transfer::TransferError;
use crate::transfer::worker::Hash;

/// Which part of a plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PartKind {
    /// The icon and the texts.
    Face,
    /// The pictures and sounds of its pages.
    Assets,
    /// The program of its pages.
    Code,
}

impl PartKind {
    /// The longest file it may be.
    #[must_use]
    pub const fn max_len(self) -> u64 {
        match self {
            Self::Face => MAX_FACE_LEN as u64,
            Self::Assets => MAX_ASSETS_LEN as u64,
            Self::Code => MAX_CODE_LEN as u64,
        }
    }
}

/// Why a part is not there.
#[derive(Clone, Debug, PartialEq, Error)]
pub enum PartError {
    /// The session is over, or was before anybody asked.
    #[error("the session is over")]
    Ended,
    /// The server has no plugins.
    #[error("the server has no plugins")]
    NotOffered,
    /// The plugin does not run.
    #[error("the plugin does not run")]
    NoSuchPlugin,
    /// The plugin has no such part.
    #[error("the plugin has no such part")]
    NoSuchPart,
    /// The parts of as many plugins are in use as may be, or more than two
    /// versions of one that was updated: in this session
    /// ([`MAX_PARTS_IN_USE`](crate::limits::MAX_PARTS_IN_USE)) or in all of the
    /// engine
    /// ([`MAX_PARTS_IN_USE_OF_ALL`](crate::limits::MAX_PARTS_IN_USE_OF_ALL)).
    #[error("the parts of too many plugins are in use")]
    TooMany,
    /// The plugin was removed, turned off or updated before the part was there.
    #[error("the plugin was replaced or removed meanwhile")]
    Replaced,
    /// The server names a length no such part may have.
    #[error("{size} bytes are more than the {max} the part may have")]
    TooLong {
        /// What the server named.
        size: u64,
        /// The limit.
        max: u64,
    },
    /// What the server sent is not what it named: another length or hash.
    #[error("the server sent something else")]
    Wrong,
    /// It came as it was named, and breaks a rule of plugins.
    #[error("the part cannot be read: {0}")]
    Unreadable(PackageError),
    /// Reading it went wrong in a way it never should. It is not tried again.
    #[error("the part could not be dealt with")]
    Broken,
    /// It is the face of a plugin with another id.
    #[error("the part is of another plugin")]
    OfAnother,
    /// It did not come in the time it has.
    #[error("the part took too long")]
    TooSlow,
    /// The server refused it, or broke off.
    #[error("the part did not come: {0}")]
    NotSent(TransferError),
}

impl PartError {
    /// Whether the part would be the same the next time: it is not asked for
    /// again, however often somebody wants it.
    #[must_use]
    pub const fn is_final(&self) -> bool {
        matches!(
            self,
            Self::Unreadable(_) | Self::OfAnother | Self::Broken | Self::TooLong { .. }
        )
    }
}

/// The pictures and sounds of a plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginAssets {
    /// The files by the names a page gives them. Each was checked: a picture is
    /// a PNG, JPEG or WebP, and a sound a WAV, within the limits of a package.
    pub files: BTreeMap<String, Bytes>,
}

/// The program of the pages of a plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginCode {
    /// The component. It imports nothing but our interface; that it is valid is
    /// for whoever compiles it to find out.
    pub component: Bytes,
    /// The hash of the part it came in: the same for the same program.
    pub sha512: [u8; 64],
}

/// A part of a plugin, by where it belongs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PartName {
    pub plugin: String,
    pub kind: PartKind,
    pub sha512: Hash,
}

/// A part that was read.
#[derive(Clone, Debug)]
pub(crate) enum Unpacked {
    Face(Arc<PluginFace>),
    Assets(Arc<PluginAssets>),
    Code(Arc<PluginCode>),
}

impl Unpacked {
    /// Reads a part that has the hash of its name. The assets and the code are
    /// in this slot, for as long as anybody has something of them.
    pub fn read(
        name: &PartName,
        bytes: &[u8],
        slot: Option<&Arc<PartSlot>>,
    ) -> Result<Self, PartError> {
        let file = |file: Vec<u8>| match slot {
            Some(slot) => held(file, slot),
            None => Bytes::from(file),
        };
        let read = match name.kind {
            PartKind::Face => {
                let face = Face::read(bytes).map_err(PartError::Unreadable)?;
                if face.manifest.plugin.id.as_str() != name.plugin {
                    return Err(PartError::OfAnother);
                }
                Self::Face(Arc::new(PluginFace::new(face, name.sha512)))
            }
            PartKind::Assets => {
                let assets = Assets::read(bytes).map_err(PartError::Unreadable)?;
                let files = assets.files.into_iter();
                let files = files.map(|(name, bytes)| (name, file(bytes)));
                Self::Assets(Arc::new(PluginAssets {
                    files: files.collect(),
                }))
            }
            PartKind::Code => {
                let code = Code::read(bytes).map_err(PartError::Unreadable)?;
                Self::Code(Arc::new(PluginCode {
                    component: file(code.component),
                    sha512: name.sha512,
                }))
            }
        };
        Ok(read)
    }
}

/// What becomes of a part somebody waits for; `None` until it is known.
pub(crate) type Outcome = Option<Result<Unpacked, PartError>>;

/// A part a caller asked for. Dropping it is saying that it is not wanted any
/// more: the fetch ends with the last of them.
#[derive(Debug)]
pub struct PartRequest<T> {
    outcome: watch::Receiver<Outcome>,
    received: Arc<AtomicU64>,
    size: u64,
    pick: fn(Unpacked) -> Option<Arc<T>>,
}

impl<T> PartRequest<T> {
    pub(crate) fn new(ticket: PartTicket, pick: fn(Unpacked) -> Option<Arc<T>>) -> Self {
        let PartTicket {
            outcome,
            received,
            size,
        } = ticket;
        Self {
            outcome,
            received,
            size,
            pick,
        }
    }

    /// Waits for the part. It may be asked again and says the same.
    ///
    /// What waits for a connection waits here as well: a session that comes
    /// back goes on with it.
    ///
    /// # Errors
    ///
    /// The [`PartError`] that says why there is none.
    pub async fn ready(&mut self) -> Result<Arc<T>, PartError> {
        let outcome = self.outcome.wait_for(Option::is_some).await;
        // Without a word from the session it is over.
        let outcome = outcome.map_err(|_| PartError::Ended)?.clone();
        let part = outcome.unwrap_or(Err(PartError::Ended))?;
        (self.pick)(part).ok_or(PartError::NoSuchPart)
    }

    /// How many bytes have come. It is a number to look at, and stays 0 for
    /// what was on the disk.
    #[must_use]
    pub fn received(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }

    /// How many bytes there are to come.
    #[must_use]
    pub const fn size(&self) -> u64 {
        self.size
    }
}

/// What the session gives whoever asks for a part.
pub(crate) struct PartTicket {
    pub outcome: watch::Receiver<Outcome>,
    pub received: Arc<AtomicU64>,
    pub size: u64,
}
