//! The key members seal the pictures they keep with.

use core::fmt;

use parties_identity::Zeroizing;
use parties_proto::limits::PICTURE_CACHE_KEY_LEN;

/// The cache key of the server: 32 random bytes it makes at its first
/// start, keeps in its database for as long as it lives, and gives to
/// every session that signs in, in the state snapshot and nowhere else
/// (`docs/architecture/06-server-design.md` section 7.1;
/// `docs/architecture/08-client-design.md` section 6.4). A client seals
/// the pictures it keeps on disk with keys derived from it and holds it
/// in memory only, so a member who is removed, and whose client does what
/// it should, cannot open them afterwards.
///
/// It is not part of [`Durable`](super::Durable), which is printed and compared: `Debug`
/// shows nothing of it, and it is wiped when dropped. It is never
/// changed: there is no rotation.
#[derive(Clone, PartialEq, Eq)]
pub struct PictureCacheKey(Zeroizing<[u8; PICTURE_CACHE_KEY_LEN]>);

impl PictureCacheKey {
    /// A new key from the operating system's generator. `None` when the
    /// system gave no random bytes.
    #[must_use]
    pub fn generate() -> Option<Self> {
        let mut bytes = Zeroizing::new([0_u8; PICTURE_CACHE_KEY_LEN]);
        getrandom::fill(bytes.as_mut_slice()).ok()?;
        Some(Self(bytes))
    }

    /// The key these bytes are: what the database held. `None` unless
    /// there are exactly 32.
    #[must_use]
    pub fn from_slice(bytes: &[u8]) -> Option<Self> {
        let mut key = Zeroizing::new([0_u8; PICTURE_CACHE_KEY_LEN]);
        if bytes.len() != key.len() {
            return None;
        }
        key.copy_from_slice(bytes);
        Some(Self(key))
    }

    /// The bytes of the key: for the snapshot of a session that signed
    /// in, and for the database.
    #[must_use]
    pub fn expose(&self) -> &[u8; PICTURE_CACHE_KEY_LEN] {
        &self.0
    }
}

impl fmt::Debug for PictureCacheKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PictureCacheKey(..)")
    }
}
