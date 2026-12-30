//! What the network part holds right now, for tests and diagnostics.

use std::sync::atomic::Ordering;

use super::{Server, video};

/// What the network part holds right now, for tests and diagnostics: every
/// value is under a named bound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    /// Connections that have not authenticated.
    pub unauthenticated: u32,
    /// Addresses the admission table remembers.
    pub addresses: usize,
    /// Connection attempts that were asked to prove their address first.
    pub retried: u64,
    /// Sessions the media table knows.
    pub peers: usize,
    /// Transfer streams open.
    pub transfers: usize,
    /// Audio datagrams forwarded (per recipient).
    pub audio_forwarded: u64,
    /// Audio datagrams dropped: not routed, over the rate, malformed.
    pub audio_dropped: u64,
    /// Video frames forwarded (per viewer).
    pub video_forwarded: u64,
    /// Video frame streams refused or dropped on the way in.
    pub video_rejected: u64,
    /// Transfer streams refused.
    pub transfers_refused: u64,
    /// Requests answered `RATE_LIMITED`.
    pub rate_limited: u64,
    /// Sessions closed because their outbox overflowed.
    pub outbox_overflows: u64,
    /// Video frames refused for a role limit, by [`video::LimitReason::index`].
    pub video_limited: [u64; video::LIMIT_REASONS],
    /// `FramesRefused` events handed to the world for a publisher.
    pub video_refusal_events: u64,
    /// Server queries answered.
    pub queries_answered: u64,
    /// Server queries not answered: malformed, switched off, over a rate,
    /// not sent.
    pub queries_refused: u64,
    /// Server queries the transport dropped because its queue was full.
    pub queries_dropped: u64,
}

impl Server {
    /// What the network part holds right now.
    #[must_use]
    pub fn probe(&self) -> Probe {
        let shared = &self.shared;
        let table = shared.table();
        let counters = &shared.counters;
        Probe {
            unauthenticated: table.unauthenticated(),
            addresses: table.len(),
            retried: counters.admission_retried.load(Ordering::Relaxed),
            peers: shared.media().peers.len(),
            transfers: shared
                .limits
                .max_transfers
                .saturating_sub(shared.transfers.available_permits()),
            audio_forwarded: counters.audio_forwarded.load(Ordering::Relaxed),
            audio_dropped: counters.audio_dropped(),
            video_forwarded: counters.video_forwarded.load(Ordering::Relaxed),
            video_rejected: counters.video_rejected.load(Ordering::Relaxed),
            transfers_refused: counters.transfers_refused.load(Ordering::Relaxed),
            rate_limited: counters.rate_limited.load(Ordering::Relaxed),
            outbox_overflows: counters.outbox_overflows.load(Ordering::Relaxed),
            video_limited: core::array::from_fn(|reason| {
                counters.video_limited[reason].load(Ordering::Relaxed)
            }),
            video_refusal_events: counters.video_refusal_events.load(Ordering::Relaxed),
            queries_answered: counters.query_answered.load(Ordering::Relaxed),
            queries_refused: counters.query_malformed.load(Ordering::Relaxed)
                + counters.query_off.load(Ordering::Relaxed)
                + counters.query_rate_limited.load(Ordering::Relaxed)
                + counters.query_send_failed.load(Ordering::Relaxed),
            queries_dropped: self
                .query_stats
                .iter()
                .map(|handle| {
                    let stats = handle.stats();
                    stats.queue_full + stats.oversized
                })
                .sum(),
        }
    }
}
