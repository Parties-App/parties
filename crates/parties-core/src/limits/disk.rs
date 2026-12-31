//! The bounds of the cache on disk ([`crate::cache`]): pictures, and the parts of
//! plugins.
//!
//! | Bound | What happens when it is reached |
//! |---|---|
//! | The limit of the setting (`parties_store::StorageSettings`, 64 MiB to 4 GiB, 256 MiB unless set), over the files of all servers as they are on disk | Before a write that would pass it, the files that were used longest ago are removed, whichever server they are of. A limit that is lowered removes them at once |
//! | [`DISK_CACHE_MAX_FILES`] | The same, by the count of files |
//! | [`DISK_CACHE_MAX_FILE_LEN`] | A longer picture is not written, and a file found in the folder that is longer than that and what sealing adds (28 bytes) is removed unread |
//! | [`DISK_CACHE_MAX_PART_LEN`] | The same for a part of a plugin |
//! | [`DISK_CACHE_PLUGIN_SHARE`] | Before a part of a plugin is written that would pass its share of the limit, the parts that were used longest ago are removed. What is left then goes with the pictures by the rule above: plugins never take more than their share, and pictures may take all that plugins leave |
//! | [`DISK_LOOKUP_BATCH`] | Further profile pictures wait for the next look at the disk; one look runs at a time, and one attachment is looked for at a time |
//! | [`DISK_CACHE_RECORD_AFTER`] | A read writes the time of the use into the file only when what the file records is older than this |
//! | [`DISK_CACHE_REST`] | After a write that failed nothing is written for this long. Pictures are shown from memory meanwhile |
//! | [`DISK_CACHE_PART_STALE`] | A file that was being written and is older than this belongs to a client that stopped: the next start removes it |

use core::time::Duration;

use parties_plugin_api::limits::MAX_ASSETS_LEN;

use super::MAX_INLINE_LEN;

/// How many files the cache on disk holds ([`crate::cache`]), whatever its
/// limit in bytes: what the index of the cache holds in memory is bounded
/// by it (some hundred bytes a file). A profile picture is usually some
/// ten kilobytes, so the count is reached before the largest limit is.
pub const DISK_CACHE_MAX_FILES: usize = 32_768;

/// The longest picture the cache on disk holds: the longest attachment
/// that is fetched into memory. A profile picture is far shorter. The
/// file of it is longer by what sealing adds, a nonce and a tag.
pub const DISK_CACHE_MAX_FILE_LEN: u64 = MAX_INLINE_LEN;

/// The longest part of a plugin the cache on disk holds: the assets are the
/// largest of the three.
pub const DISK_CACHE_MAX_PART_LEN: u64 = MAX_ASSETS_LEN as u64;

/// The parts of plugins have at most one of so many shares of the limit of the
/// cache: half of it. At the smallest limit that is 32 MiB, one plugin of the
/// largest size and something over.
pub const DISK_CACHE_PLUGIN_SHARE: u64 = 2;

/// How many profile pictures are looked for on disk in one go.
pub const DISK_LOOKUP_BATCH: usize = 32;

/// How old the use a file records has to be before a read records a new
/// one. A read is then a write once a day at most, and the order in which
/// files go is off by no more than a day across runs. Within a run the
/// order is exact: it is kept in memory.
pub const DISK_CACHE_RECORD_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// How long nothing is written to the cache on disk after a write failed:
/// a full disk is not written to once for every picture.
pub const DISK_CACHE_REST: Duration = Duration::from_secs(60);

/// How old a file that was being written has to be before a start removes
/// it: far longer than a write takes, so that the file of a second client
/// that runs on the same folder is left alone.
pub const DISK_CACHE_PART_STALE: Duration = Duration::from_secs(60 * 60);
