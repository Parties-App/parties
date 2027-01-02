//! The bounds of the parts of plugins
//! (`docs/architecture/21-plugins.md` section 7). How long each may be, and
//! what it may hold, is in `parties_plugin_api::limits`; what of them stays on
//! disk is in [`disk`](super::disk).
//!
//! | Bound | What happens when it is reached |
//! |---|---|
//! | One part of a session at a time | The others wait: what a caller asked for goes first, then the faces. It takes one of the file streams of the connection, and only one that no upload, download or picture uses. A part nobody wants any more ends before the next begins: a fetch at once, and what is done on the disk or to unpack it at its next step |
//! | [`PART_WORK_AT_ONCE`] | So many parts are read, unpacked or written at a time in all sessions of the engine. The others wait |
//! | The length the server names, and the one a part may have at most | A part that is named longer is not asked for ([`PartError::TooLong`](crate::PartError::TooLong)), and one that turns out longer is refused ([`PartError::Wrong`](crate::PartError::Wrong)), as is one that ends early ([`PartError::NotSent`](crate::PartError::NotSent)) |
//! | [`PART_TIME`], [`PART_SLOWEST_RATE`] | A part that is not there after the first and its length at the second is given up ([`PartError::TooSlow`](crate::PartError::TooSlow)), however steadily it comes |
//! | [`PART_RETRY_MIN`], [`PART_RETRY_MAX`] | A part that did not come is not asked for again before the first, then twice as long each time up to the second. One that came with other bytes than its hash waits the longest at once, and one that cannot be read is not fetched again. Who asks meanwhile is told what went wrong |
//! | [`PART_FETCH_EVERY`] | What a person wants, by opening a page, is a new try: the wait above is not for them, and goes on for everything else. But no part other than a face is fetched twice within this, whoever wants it and whatever became of it before. It is asked for when the time is over, and until then whoever wants it waits for it |
//! | [`MAX_FAILED_PARTS`] | A session remembers so many parts that did not come, whether or not the server names them and through every reconnect, and so many it fetched within [`PART_FETCH_EVERY`]. The one longest ago is forgotten |
//! | [`FACE_READS`], [`FACE_FETCHES`] | A session looks for so many faces where they may be kept, and fetches so many, at once and then one after the other. The rest wait: until then a plugin that was updated has the face it had. A face the session had before costs nothing, as long as it is kept: only a server that changes its plugins all the time gets there |
//! | [`MAX_KEPT_FACES`], [`KEPT_FACE_BYTES`] | So many faces that are not shown stay with a session, the last each plugin had, for when it runs again or goes back to that version. The one that went longest ago makes room, and would be looked for and fetched as if it were new. All of them go with the session |
//! | [`MAX_PARTS_IN_USE`] | One more plugin whose assets, or whose code, somebody wants or has is refused with [`PartError::TooMany`](crate::PartError::TooMany). A part counts until the last who has a piece of it lets go, also one of a version that was replaced |
//! | [`PART_VERSIONS_IN_A_PLACE`] | The part that replaces another has the place of that one, so an update is not refused for what is still in use of the version before. One more version needs a place of its own while somebody has something of both |
//! | [`MAX_PARTS_IN_USE_OF_ALL`] | The same, over all sessions of the engine |
//! | [`PART_MEMORY_BYTES`] | Without a disk to keep them on, or with a full one, the engine holds so much of the parts in memory. The one used longest ago goes, and is fetched again when it is asked for |
//! | [`MAX_ACTIVITY_STATUS_CHARS`](parties_proto::limits::MAX_ACTIVITY_STATUS_CHARS), [`MAX_PLUGIN_ANSWER_CHARS`](parties_proto::limits::MAX_PLUGIN_ANSWER_CHARS) | A line or an answer that is longer once it is put together is cut there |

use core::time::Duration;

use parties_plugin_api::limits::MAX_FACE_LEN;
use parties_proto::limits::{MAX_PLUGINS, RateLimit};

use super::MAX_OPEN_PAGES;

/// How long a part may take, before its length is counted, unless
/// [`EngineConfig::part_timeout`](crate::EngineConfig::part_timeout) says
/// otherwise.
pub const PART_TIME: Duration = Duration::from_secs(60);

/// How many bytes of a part have to come in a second on the whole. At that rate
/// the largest assets take 17 minutes.
pub const PART_SLOWEST_RATE: u64 = 16 * 1024;

/// The first wait before a part that did not come is asked for again.
pub const PART_RETRY_MIN: Duration = Duration::from_secs(5);

/// The longest wait before a part that did not come is asked for again.
pub const PART_RETRY_MAX: Duration = Duration::from_secs(10 * 60);

/// How long after a part was asked for it is asked for again at the earliest,
/// however fast somebody presses.
pub const PART_FETCH_EVERY: Duration = Duration::from_secs(2);

/// How many parts that did not come a session remembers. All a server names at
/// once are 96, three of each plugin.
pub const MAX_FAILED_PARTS: usize = 256;

/// How many faces a session looks for where they may be kept: those of a server
/// with as many plugins as it may have four times at once, then one a minute.
pub const FACE_READS: RateLimit = RateLimit {
    count: 1,
    period: Duration::from_secs(60),
    burst: 4 * MAX_PLUGINS as u32,
};

/// How many faces a session fetches: those of a server with as many plugins as
/// it may have twice at once, then one in ten minutes. A server that changes
/// them all the time has at most 144 MiB a day written to the disk.
pub const FACE_FETCHES: RateLimit = RateLimit {
    count: 1,
    period: Duration::from_secs(10 * 60),
    burst: 2 * MAX_PLUGINS as u32,
};

/// How many faces that are not shown a session keeps: those of a server that
/// starts anew, with as many plugins as it may have.
pub const MAX_KEPT_FACES: usize = MAX_PLUGINS;

/// How many bytes these faces have together, with their texts as they are held:
/// as much as so many have when each is as long as a face may be.
pub const KEPT_FACE_BYTES: usize = MAX_KEPT_FACES * MAX_FACE_LEN;

/// How many parts are read, unpacked or written at once in all sessions of the
/// engine: each may take a second, and up to 64 MiB.
pub const PART_WORK_AT_ONCE: usize = 2;

/// Of how many plugins the assets are wanted or in use in a session at once, and
/// of how many the code: as many as it may have pages open. The assets of each
/// are up to 64 MiB unpacked.
pub const MAX_PARTS_IN_USE: usize = MAX_OPEN_PAGES;

/// How many versions of a part have one of these places together: the one that
/// was replaced, and the one that replaces it. So the assets of a session are up
/// to 512 MiB unpacked, and those of all of them 1 GiB.
pub const PART_VERSIONS_IN_A_PLACE: usize = 2;

/// The same for all sessions of the engine together.
pub const MAX_PARTS_IN_USE_OF_ALL: usize = 2 * MAX_PARTS_IN_USE;

/// How many bytes of parts, as they came, the engine holds in memory for all
/// its sessions: only what the cache on disk did not take.
pub const PART_MEMORY_BYTES: usize = 32 * 1024 * 1024;
