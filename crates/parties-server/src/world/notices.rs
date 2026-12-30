//! What the host is told when the server starts.

use parties_perm::UserId;

/// What [`World::open`](super::World::open) found that the host is told when the server
/// starts, one line each ([`World::start_notices`](super::World::start_notices)). None of them stops the
/// server: each says that something the host set is not in effect, and
/// what to do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartNotice {
    /// The configuration names the owner key that `owner reset` set aside.
    /// It names nobody until the line names another key.
    OwnerKeySetAside,
    /// The configuration names a key the recorded owner does not hold. The
    /// recorded owner stands.
    OwnerKeyNotTheOwners {
        /// The recorded owner.
        owner: UserId,
    },
    /// The server has no owner, and no account holds the key the
    /// configuration names: that key becomes the owner when it signs in.
    OwnerKeyHasNoAccount,
}

impl core::fmt::Display for StartNotice {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::OwnerKeySetAside => f.write_str(
                "`key` under `[owner]` in server.toml (or PARTIES_OWNER_KEY) names the key that \
                 `owner reset` set aside, so it names nobody: remove the line or name another \
                 key. The first join code decides who owns the server",
            ),
            Self::OwnerKeyNotTheOwners { owner } => write!(
                f,
                "`key` under `[owner]` in server.toml (or PARTIES_OWNER_KEY) names a key the \
                 owner (member {}) does not hold: the owner the server recorded stands and the \
                 line changes nothing. `parties-server owner reset` takes the ownership away \
                 first",
                owner.0
            ),
            Self::OwnerKeyHasNoAccount => f.write_str(
                "no account holds the key that `key` under `[owner]` in server.toml (or \
                 PARTIES_OWNER_KEY) names: the server has no owner until that key signs in",
            ),
        }
    }
}
