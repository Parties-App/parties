//! The bounds of the voice of a session.
//!
//! | Bound | What happens when it is reached |
//! |---|---|
//! | The audio worker's queue of encoded packets (32 packets, 640 ms: `parties_audio::worker::OUTGOING_QUEUE_PACKETS`) | The worker never waits: a packet the queue has no room for is dropped and counted by the queue. It only fills while no session drains it, and then the audio thread empties it |
//! | [`VOICE_SEND_BACKLOG`] | The session that sends fell behind: all but the newest packets of the queue are dropped, oldest first, and counted ([`VoiceDiagnostics::stale`](crate::VoiceDiagnostics::stale)) |
//! | The datagram backlog gate (32 datagrams, or 200 ms for the oldest: `parties_media::DatagramBacklogLimits::CLIENT`) | A voice datagram is not handed to the transport and is counted ([`VoiceDiagnostics::gate_dropped`](crate::VoiceDiagnostics::gate_dropped)); after the queue drained, voice is held off for 100 ms |
//! | The transport's datagram send buffer (32 KiB, [`EngineConfig::transport`](crate::EngineConfig::transport)) | The transport drops the oldest datagram ([`VoiceDiagnostics::evicted`](crate::VoiceDiagnostics::evicted)). The gate keeps the queue far below it |
//! | The transport's datagram receive buffer (64 KiB) | The transport drops the oldest datagram that was not read. Nothing counts it |
//! | [`DATAGRAM_READ_BATCH`] | The session task turns to its other inputs and comes back for the rest |
//! | [`VOICE_RATE_PER_SECOND`], [`VOICE_RATE_BURST`] | A track over the cap: the datagram is dropped and counted ([`VoiceDiagnostics::rate_limited`](crate::VoiceDiagnostics::rate_limited)) |
//! | The audio worker's queue of received packets (128 packets: `parties_audio::worker::INCOMING_QUEUE_PACKETS`) | The packet is dropped and counted ([`VoiceDiagnostics::overflowed`](crate::VoiceDiagnostics::overflowed)) |
//! | [`MAX_ROUTED_TRACKS`] | Tracks beyond it are not played; their datagrams count as [`VoiceDiagnostics::unknown_sender`](crate::VoiceDiagnostics::unknown_sender). The mixer of `parties-audio` holds 64 sources and refuses more itself |
//! | [`MAX_SPEAKING_ROWS`] | A session beyond it never shows as speaking |
//! | [`SPEAKING_RELEASE`], [`SPEAKING_MIN_INTERVAL`], [`SPEAKING_TICK`] | A speaking row turns off this long after the last audible packet, changes at most this often, and is looked at this often |
//! | [`MAX_SEQUENCE_GAP`] | A jump of sequence numbers beyond it is a sender that started over, not loss |
//! | [`DIAGNOSTICS_INTERVAL`] | The diagnostics of a session are published at most this often |
//! | [`LEAVE_CAUSE_GRACE`] | A leave of the voice room the session did not ask for, and the end of a share's track, wait this long for the event that says why; then the leave counts as a removal and the share as ended by the server ([`LeaveCause`](crate::LeaveCause)) |

use core::time::Duration;

use parties_proto::limits::MAX_AUDIO_DATAGRAMS_PER_SECOND;

/// How many encoded packets may wait between the audio worker and the
/// session that sends them before the session drops the oldest: 100 ms of
/// voice. In steady state one packet waits, for less than a millisecond.
pub const VOICE_SEND_BACKLOG: usize = 5;

/// How many datagrams a session reads in one go before it looks at its
/// other inputs again.
pub const DATAGRAM_READ_BATCH: usize = 32;

/// How many audio datagrams per second one track may deliver
/// (`docs/architecture/03-protocol-v2.md` section 6.2).
pub const VOICE_RATE_PER_SECOND: u32 = MAX_AUDIO_DATAGRAMS_PER_SECOND;

/// How many audio datagrams of one track may arrive at once: 600 ms of
/// voice that a network held back and delivers in one go.
pub const VOICE_RATE_BURST: u32 = 30;

/// How many tracks of a voice room a session routes to the mixer.
pub const MAX_ROUTED_TRACKS: usize = 256;

/// How many sessions of a voice room are followed for the speaking
/// indicator: one per routed track, and the user's own.
pub const MAX_SPEAKING_ROWS: usize = MAX_ROUTED_TRACKS + 1;

/// How long a member counts as speaking after their last audible packet. A
/// packet is 20 ms, and a burst of loss should not make a row blink.
pub const SPEAKING_RELEASE: Duration = Duration::from_millis(250);

/// The shortest time between two changes of one speaking row.
pub const SPEAKING_MIN_INTERVAL: Duration = Duration::from_millis(100);

/// How often the speaking rows are brought up to date. No row changes
/// more often than this, whatever arrives.
pub const SPEAKING_TICK: Duration = Duration::from_millis(50);

/// The quietest level, in -dBov, at which a voice packet counts as
/// audible for the speaking indicator: -60 dBov, the floor of the meters.
/// The level is the byte of the audio header
/// (`docs/architecture/03-protocol-v2.md` section 6.1).
pub const SPEAKING_MAX_LEVEL_DBOV: u8 = 60;

/// The largest jump of sequence numbers that is read as loss or
/// reordering: a minute of voice. Beyond it the sender started over.
pub const MAX_SEQUENCE_GAP: u16 = 3_000;

/// How often the diagnostics of a session are sampled and published.
pub const DIAGNOSTICS_INTERVAL: Duration = Duration::from_secs(1);

/// How long the session waits, after the server took it out of its voice
/// room or ended the track of a share without a request of its own, for
/// the event that says why: the server ends the tracks first, then says
/// where the session went, then deletes a room that was deleted, one
/// event after the other. What has not been explained by then was a
/// removal (or, for a track alone, the server ending the share).
pub const LEAVE_CAUSE_GRACE: Duration = Duration::from_secs(1);
