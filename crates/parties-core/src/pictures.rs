//! Profile pictures
//! (`docs/architecture/13-profiles-access-and-hardware-keys.md` section 3).
//!
//! A picture is addressed by its SHA-512 everywhere: a member record
//! carries the hash, and a client that holds the bytes of that hash shows
//! them without asking. The engine keeps one cache for all its sessions,
//! so the same picture on five servers is fetched once.
//!
//! - **Asking.** [`SessionHandle::picture_of`](crate::SessionHandle::picture_of)
//!   answers at once: the bytes, "not yet", or "none". "Not yet" has
//!   started a fetch; when it ends the session publishes
//!   [`Change::Picture`](crate::Change::Picture) with the hash, and the
//!   next question is answered with the bytes.
//! - **Fetching.** Hashes that are asked for are fetched together, sixteen
//!   to a request, and each once however many members use it.
//! - **Checking.** What a server sends for a hash is taken only when it is
//!   at most 128 KiB, has that hash, is the JPEG or PNG it claims to be,
//!   and is no larger than 256 by 256 pixels. Anything else is refused and
//!   counted, and the hash is not asked for again for a while.
//! - **The user's own picture** comes from the caller cropped and encoded.
//!   The engine checks its size, its format and its dimensions before it
//!   stores it in the client database and tells the servers
//!   ([`Engine::set_picture`](crate::Engine::set_picture)).
//!
//! The cache here is in memory. Behind it is the cache on disk of the
//! engine ([`crate::cache`]), when the host gave it a folder: a picture
//! memory does not hold is looked for there, in the folder of the
//! session's server and with the key that server gave at sign-in, before
//! the server is asked, and a picture a server sent is written there
//! once it passed the checks. What the disk hands out has the hash it was
//! asked for by and is checked like a picture of a server otherwise
//! ([`from_kept`]). The client database has a place for the user's own
//! picture and none for those of others.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use parties_proto::bytes::Bytes;
use parties_proto::limits::{MAX_PICTURE_LEN, PICTURE_HASH_LEN, PICTURE_SIDE_PIXELS};
use parties_proto::picture::{jpeg_size, png_size};
use parties_proto::v2::PictureFormat;
use sha2::{Digest, Sha512};
use thiserror::Error;
use tokio::runtime::Handle;
use tokio::time::Instant;

use crate::cache::DiskCache;
use crate::cache::seal::ServerKeys;
use crate::engine::SessionId;
use crate::error::RequestError;
use crate::parts::PartStore;
use crate::transfer::TransferError;
use crate::transfer::inline::InlineStore;

/// The SHA-512 of a picture: its name everywhere. An attachment that is
/// shown in place ([`crate::transfer::inline`]) is named the same way.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PictureHash([u8; PICTURE_HASH_LEN]);

impl PictureHash {
    /// The hash a member record carries; `None` for an empty one (no
    /// picture) and for one of another length.
    #[must_use]
    pub fn from_slice(bytes: &[u8]) -> Option<Self> {
        <[u8; PICTURE_HASH_LEN]>::try_from(bytes).ok().map(Self)
    }

    /// This hash, of a file that is named by it like a picture.
    pub(crate) const fn new(sha512: [u8; PICTURE_HASH_LEN]) -> Self {
        Self(sha512)
    }

    /// The hash of these bytes.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha512::digest(bytes).into())
    }

    /// The 64 bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; PICTURE_HASH_LEN] {
        &self.0
    }
}

impl core::fmt::Debug for PictureHash {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("PictureHash(")?;
        for byte in &self.0[..6] {
            write!(f, "{byte:02x}")?;
        }
        f.write_str("..)")
    }
}

/// A profile picture: the file as its owner made it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// JPEG or PNG, as the content says.
    pub format: PictureFormat,
    /// The file: at most 128 KiB, at most 256 by 256 pixels. Decoding it
    /// is the caller's.
    pub bytes: Bytes,
}

/// What the engine has for the picture of a member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PictureLookup {
    /// The member has no picture, or the mirror does not hold the member.
    None,
    /// The picture.
    Ready(Picture),
    /// Not yet: it is being fetched, and
    /// [`Change::Picture`](crate::Change::Picture) says when it is there.
    Pending,
    /// The server does not hold the picture, or sent something that is not
    /// it. It is asked for again after
    /// [`PICTURE_RETRY_AFTER`](crate::limits::PICTURE_RETRY_AFTER).
    Unavailable,
}

/// Why a picture is not taken as the user's, or was not taken by a server.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PictureError {
    /// The file is empty.
    #[error("the picture is empty")]
    Empty,
    /// The file is larger than a picture may be.
    #[error("{len} bytes are more than the {max} a picture may have")]
    TooLarge {
        /// The length of the file.
        len: usize,
        /// The limit.
        max: usize,
    },
    /// The file is neither a JPEG nor a PNG.
    #[error("the picture is neither a JPEG nor a PNG")]
    Format,
    /// The picture is not 256 by 256 pixels.
    #[error("the picture is {width} by {height} pixels, not 256 by 256")]
    Dimensions {
        /// The width of the picture.
        width: u32,
        /// Its height.
        height: u32,
    },
    /// The client database did not take the picture.
    #[error("the picture could not be stored")]
    Store,
    /// A server refused the new profile.
    #[error(transparent)]
    Request(#[from] RequestError),
    /// Sending the picture to a server failed.
    #[error("the picture was not uploaded: {0}")]
    Upload(TransferError),
}

/// What became of a change of the user's picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureUpdate {
    /// The hash of the new picture; `None` when the picture was removed.
    pub hash: Option<PictureHash>,
    /// The sessions that were connected, and how each server took the
    /// change. A session that was not connected presents the picture when
    /// it next signs in.
    pub sessions: Vec<(SessionId, Result<(), PictureError>)>,
}

/// The format of a picture file and the size in pixels it states, read
/// from its header without decoding it. `None` for a file that is neither
/// a JPEG nor a PNG, or whose header is cut short.
pub(crate) fn inspect(bytes: &[u8]) -> Option<(PictureFormat, u32, u32)> {
    if let Some((width, height)) = png_size(bytes) {
        return Some((PictureFormat::Png, width, height));
    }
    jpeg_size(bytes).map(|(width, height)| (PictureFormat::Jpeg, width, height))
}

/// Checks a file the caller gives as the user's picture: 1 byte to
/// 128 KiB, a JPEG or a PNG, 256 by 256 pixels. Returns its format.
///
/// # Errors
///
/// The [`PictureError`] of the first rule the file breaks.
pub fn check_own(bytes: &[u8]) -> Result<PictureFormat, PictureError> {
    if bytes.is_empty() {
        return Err(PictureError::Empty);
    }
    if bytes.len() > MAX_PICTURE_LEN {
        return Err(PictureError::TooLarge {
            len: bytes.len(),
            max: MAX_PICTURE_LEN,
        });
    }
    let (format, width, height) = inspect(bytes).ok_or(PictureError::Format)?;
    if (width, height) != (PICTURE_SIDE_PIXELS, PICTURE_SIDE_PIXELS) {
        return Err(PictureError::Dimensions { width, height });
    }
    Ok(format)
}

/// Checks what a server sent as the picture with the hash `wanted`: the
/// size, the hash, the format it claims against the content, and that it
/// states no more than 256 by 256 pixels.
pub(crate) fn check_fetched(wanted: &PictureHash, format: PictureFormat, bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > MAX_PICTURE_LEN || PictureHash::of(bytes) != *wanted {
        return false;
    }
    inspect(bytes).is_some_and(|(found, width, height)| {
        found == format
            && (1..=PICTURE_SIDE_PIXELS).contains(&width)
            && (1..=PICTURE_SIDE_PIXELS).contains(&height)
    })
}

/// The picture that bytes of the cache on disk are, when they are one:
/// a JPEG or a PNG of at most 128 KiB that states no more than 256 by 256
/// pixels. The bytes have the hash they were asked for by; the cache
/// checked that.
pub(crate) fn from_kept(bytes: Bytes) -> Option<Picture> {
    if bytes.is_empty() || bytes.len() > MAX_PICTURE_LEN {
        return None;
    }
    let (format, width, height) = inspect(&bytes)?;
    let fits =
        (1..=PICTURE_SIDE_PIXELS).contains(&width) && (1..=PICTURE_SIDE_PIXELS).contains(&height);
    fits.then_some(Picture { format, bytes })
}

struct Cached {
    picture: Picture,
    /// When the picture was last asked for, on the cache's own counter.
    used: u64,
}

/// Pictures by hash, least recently used first out. Pure: a map with two
/// bounds.
pub(crate) struct PictureCache {
    rows: BTreeMap<PictureHash, Cached>,
    /// The bytes of all pictures held.
    bytes: usize,
    clock: u64,
    max_bytes: usize,
    max_rows: usize,
    /// Hashes no server had the picture of, and when to ask again.
    missing: BTreeMap<PictureHash, Instant>,
    max_missing: usize,
}

impl PictureCache {
    pub(crate) fn new(max_bytes: usize, max_rows: usize, max_missing: usize) -> Self {
        Self {
            rows: BTreeMap::new(),
            bytes: 0,
            clock: 0,
            max_bytes,
            max_rows: max_rows.max(1),
            missing: BTreeMap::new(),
            max_missing: max_missing.max(1),
        }
    }

    /// The picture with this hash. Asking keeps it in the cache longer.
    pub(crate) fn get(&mut self, hash: &PictureHash) -> Option<Picture> {
        self.clock += 1;
        let row = self.rows.get_mut(hash)?;
        row.used = self.clock;
        Some(row.picture.clone())
    }

    /// Whether the cache holds the picture, without touching it.
    pub(crate) fn contains(&self, hash: &PictureHash) -> bool {
        self.rows.contains_key(hash)
    }

    /// Adds a picture. The pictures that were asked for longest ago make
    /// room, until the cache is within its bounds again.
    pub(crate) fn insert(&mut self, hash: PictureHash, picture: Picture) {
        self.clock += 1;
        self.missing.remove(&hash);
        let len = picture.bytes.len();
        if let Some(old) = self.rows.insert(
            hash,
            Cached {
                picture,
                used: self.clock,
            },
        ) {
            self.bytes -= old.picture.bytes.len();
        }
        self.bytes += len;
        while self.rows.len() > self.max_rows || self.bytes > self.max_bytes {
            let oldest = self
                .rows
                .iter()
                .filter(|(held, _)| **held != hash)
                .min_by_key(|(_, row)| row.used)
                .map(|(held, _)| *held);
            let Some(oldest) = oldest else {
                break;
            };
            if let Some(row) = self.rows.remove(&oldest) {
                self.bytes -= row.picture.bytes.len();
            }
        }
    }

    /// Remembers that no picture came for a hash, until `until`.
    pub(crate) fn set_missing(&mut self, hash: PictureHash, until: Instant) {
        if self.missing.len() >= self.max_missing && !self.missing.contains_key(&hash) {
            // The entry that runs out first makes room.
            let first = self
                .missing
                .iter()
                .min_by_key(|(_, until)| **until)
                .map(|(held, _)| *held);
            if let Some(first) = first {
                self.missing.remove(&first);
            }
        }
        self.missing.insert(hash, until);
    }

    /// Whether a hash is known to have no picture right now.
    pub(crate) fn is_missing(&mut self, hash: &PictureHash, now: Instant) -> bool {
        match self.missing.get(hash) {
            Some(until) if *until > now => true,
            Some(_) => {
                self.missing.remove(hash);
                false
            }
            None => false,
        }
    }

    /// How many pictures the cache holds.
    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }

    /// How many bytes of pictures the cache holds.
    pub(crate) const fn bytes(&self) -> usize {
        self.bytes
    }

    /// Forgets every picture. What no server had is still not asked for
    /// again before its time.
    pub(crate) fn clear(&mut self) {
        self.rows.clear();
        self.bytes = 0;
    }
}

/// The picture cache of an engine, shared by its sessions. The lock guards
/// plain data and is never held across an `await`.
pub(crate) struct PictureStore {
    cache: Mutex<PictureCache>,
    /// The attachments held in memory to be shown in place
    /// ([`crate::transfer::inline`]): beside the profile pictures, because
    /// a session's handle hands out both, and with a budget of their own.
    pub(crate) inline: InlineStore,
    /// What the sessions share of the parts of plugins ([`crate::parts`]).
    pub(crate) parts: PartStore,
    /// The cache on disk behind them, when the host gave the engine a
    /// folder for it. Its calls block: they are made on the blocking pool.
    pub(crate) disk: Option<Arc<DiskCache>>,
}

impl PictureStore {
    pub(crate) fn new(disk: Option<Arc<DiskCache>>) -> Self {
        use crate::limits::{MAX_CACHED_PICTURES, MAX_MISSING_PICTURES, PICTURE_CACHE_BYTES};
        Self {
            cache: Mutex::new(PictureCache::new(
                PICTURE_CACHE_BYTES,
                MAX_CACHED_PICTURES,
                MAX_MISSING_PICTURES,
            )),
            inline: InlineStore::new(),
            parts: PartStore::default(),
            disk,
        }
    }

    /// Forgets every picture, every attachment and every part of a plugin
    /// held in memory.
    pub(crate) fn forget(&self) {
        self.parts.memory.clear();
        self.with(PictureCache::clear);
        self.inline
            .with(crate::transfer::inline::InlineCache::clear);
    }

    /// Writes bytes a server sent, which passed their checks, to the
    /// cache on disk, sealed with the keys of that server: on the
    /// blocking pool, and nobody waits for it. A write that fails is the
    /// cache's to count; the bytes are in memory all the same.
    pub(crate) fn keep(
        &self,
        runtime: &Handle,
        now: u64,
        keys: &Arc<ServerKeys>,
        files: Vec<(PictureHash, Bytes)>,
    ) {
        let Some(disk) = &self.disk else {
            return;
        };
        if files.is_empty() {
            return;
        }
        let disk = Arc::clone(disk);
        let keys = Arc::clone(keys);
        // Not waited for: a write that the end of the runtime cuts off
        // leaves a file without a name, which the next start removes.
        drop(runtime.spawn_blocking(move || {
            for (hash, bytes) in files {
                if let Err(error) = disk.put(&keys, hash, &bytes, now) {
                    tracing::debug!(%error, "a picture was not kept on disk");
                }
            }
        }));
    }

    /// Runs `work` on the cache.
    pub(crate) fn with<R>(&self, work: impl FnOnce(&mut PictureCache) -> R) -> R {
        work(&mut self.cache.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// How many pictures and how many bytes of them the cache holds.
    pub(crate) fn usage(&self) -> (usize, usize) {
        self.with(|cache| (cache.len(), cache.bytes()))
    }
}

#[cfg(test)]
pub(crate) mod tests;
