//! What a session takes in from the state snapshot of a connection: its
//! first one before its task runs, and that of every reconnect.

use parties_identity::PublicKey;
use parties_proto::v2::{AuthOk, Ready};
use parties_store::{PartyAddress, PartyId};
use parties_transport::ClientSession;

use super::SessionTask;
use crate::cache::seal::CacheSecret;
use crate::session::wire::Live;
use crate::state::{Change, SessionState};

/// The state a session starts with, and the cache key the server sent, which
/// is the task's to hold and no part of the state.
///
/// The state a caller reads the moment `connect` returns is the server's
/// snapshot, not an empty one.
pub(crate) fn first_state(
    session: &mut ClientSession,
    server_key: PublicKey,
    address: PartyAddress,
    party: PartyId,
) -> (SessionState, Option<CacheSecret>) {
    let mut ready = core::mem::take(&mut session.ready);
    let cache_key = CacheSecret::take(&mut ready);
    let time = ready.party_time_ms;
    let mut state = SessionState::new(server_key, address, Some(party), ready, &session.accepted);
    state.use_features(&session.server.features);
    let round_trip = session.connection.rtt();
    state.plugins.time.begins(time, round_trip);
    (state, cache_key)
}

impl SessionTask {
    /// The snapshot of a reconnect takes the place of the state.
    pub(super) fn install(
        &mut self,
        live: &mut Live,
        mut ready: Ready,
        accepted: &AuthOk,
        features: &[String],
    ) {
        // The key is taken out before the snapshot goes anywhere.
        let key = CacheSecret::take(&mut ready);
        self.enter_cache(key);
        let time = ready.party_time_ms;
        self.state.install(ready, accepted);
        self.state.use_features(features);
        let round_trip = live.connection.rtt();
        self.state.plugins.time.begins(time, round_trip);
        self.batch.push(Change::Reset);
        self.batch.push(Change::Connection);
        self.record_connected();
        self.rejoin(live);
        // The open chats are brought up to date, and the read markers the
        // server did not confirm are sent again.
        self.chat_reconnected(live);
    }
}
