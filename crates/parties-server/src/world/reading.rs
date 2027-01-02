//! What of the world the network part and the tests may read.

use std::sync::Arc;

use parties_identity::PublicKey;
use parties_perm::{ChannelId, Timestamp, UserId};
use parties_proto::ids::SessionId;
use parties_proto::v2;

use super::{World, hello_info};
use crate::model::Durable;
use crate::outcome::HelloInfo;
use crate::routing::RoutingTable;
use crate::settings::WorldConfig;
use crate::storage::Storage;

impl World {
    /// Everything the world holds that is also in the database. After
    /// every call it equals what [`Storage::load`] returns.
    #[must_use]
    pub const fn durable(&self) -> &Durable {
        &self.d
    }

    /// The database, for reading: the audit log, a consistency check.
    #[must_use]
    pub const fn storage(&self) -> &Storage {
        &self.storage
    }

    /// Gives the database back, for a clean shutdown or a restart.
    #[must_use]
    pub fn into_storage(self) -> Storage {
        self.storage
    }

    /// What the host configured.
    #[must_use]
    pub const fn config(&self) -> &WorldConfig {
        &self.config
    }

    /// The current routing table.
    #[must_use]
    pub fn routing(&self) -> Arc<RoutingTable> {
        Arc::clone(&self.routing)
    }

    /// What `HelloAck` announces: the server name unless hidden, and what a
    /// new identity needs to become a member.
    #[must_use]
    pub fn hello_info(&self) -> HelloInfo {
        hello_info(&self.d.settings)
    }

    /// What [`World::hello_info`] says, if that is new since this was asked last.
    pub(super) fn new_hello(&mut self) -> Option<HelloInfo> {
        let hello = self.hello_info();
        if hello == self.hello {
            return None;
        }
        self.hello.clone_from(&hello);
        Some(hello)
    }

    /// What the server query may say, before the operator's setting is
    /// applied, and that setting (`docs/architecture/03-protocol-v2.md`
    /// section 8). The network part caches it and answers queries from the
    /// cache.
    #[must_use]
    pub fn query_facts(&self) -> (parties_proto::query::QueryInfo, v2::QueryVisibility) {
        use parties_proto::query::{MAX_NAME_LEN, QueryFlags, QueryInfo};
        use parties_proto::version::{PROTOCOL_MAJOR, PROTOCOL_MINOR};
        let settings = &self.d.settings;
        let mut flags = QueryFlags::EMPTY;
        if matches!(
            settings.join_policy,
            crate::settings::JoinPolicy::Password | crate::settings::JoinPolicy::JoinCode
        ) {
            flags = flags | QueryFlags::REQUIRES_JOIN_CREDENTIAL;
        }
        let capacity = match settings.max_sessions {
            0 => self.config.max_sessions,
            setting => setting.min(self.config.max_sessions),
        };
        // The name is at most 64 characters; the cut is a guard only.
        let mut name = settings.name.clone();
        while name.len() > MAX_NAME_LEN {
            name.pop();
        }
        let minor = u16::try_from(PROTOCOL_MINOR).unwrap_or(u16::MAX);
        let info = QueryInfo {
            server_key: *self.config.server_identity.as_bytes(),
            flags,
            protocol_major: u8::try_from(PROTOCOL_MAJOR).unwrap_or(u8::MAX),
            protocol_minor_min: 0,
            protocol_minor_max: minor,
            users: u32::try_from(self.sessions.len()).unwrap_or(u32::MAX),
            capacity,
            name,
        };
        (info, settings.query_visibility.to_wire())
    }

    /// Whether the server has an owner. While it has none, the host may
    /// have issued the join code that makes one
    /// ([`World::issue_owner_code`]).
    #[must_use]
    pub const fn has_owner(&self) -> bool {
        self.d.owner.is_some()
    }

    /// How many sessions are connected.
    #[must_use]
    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }

    /// The connected sessions, in ascending order.
    pub fn sessions(&self) -> impl Iterator<Item = SessionId> {
        self.sessions.keys().copied()
    }

    /// The member a session belongs to; `None` when the world does not
    /// know the session (any more).
    #[must_use]
    pub fn session_user(&self, session: SessionId) -> Option<UserId> {
        self.sessions.get(&session).map(|session| session.user)
    }

    /// Whether a session is a local session: one that signed in with the
    /// local token of this run ([`World::admit_local`]).
    #[must_use]
    pub fn session_is_local(&self, session: SessionId) -> bool {
        self.sessions
            .get(&session)
            .is_some_and(|session| session.local)
    }

    /// The voice channel a session is in.
    #[must_use]
    pub fn session_voice_channel(&self, session: SessionId) -> Option<ChannelId> {
        self.sessions
            .get(&session)
            .and_then(|session| session.seat.as_ref())
            .map(|seat| seat.channel)
    }

    /// The channels a session has been told about: exactly the ones its
    /// member may view.
    #[must_use]
    pub fn session_channels(&self, session: SessionId) -> Vec<ChannelId> {
        self.sessions
            .get(&session)
            .map(|session| session.view.channels().collect())
            .unwrap_or_default()
    }

    /// The account that holds a key.
    #[must_use]
    pub fn user_of_key(&self, key: &PublicKey) -> Option<UserId> {
        self.keys.get(key).copied()
    }

    /// The next instant at which something becomes due without a request:
    /// a timeout or a ban ends, a new member stops being new, a join code
    /// expires, a member who disconnected is shown as offline, an upload
    /// runs out of time, the retention settings are carried out. The task
    /// that owns the world calls [`World::tick`] no later than this.
    pub fn next_deadline(&mut self) -> Option<Timestamp> {
        self.cached_deadline()
    }
}
