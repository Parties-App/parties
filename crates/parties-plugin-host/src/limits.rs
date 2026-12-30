//! Every bound for a running plugin, with the section of
//! docs/architecture/21-plugins.md it comes from. What a manifest may ask for
//! is in [`parties_plugin_api::limits`].

use std::time::Duration;

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;

// Section 4.1: the queues.

/// The most messages of one page that wait for the plugin.
pub const MAX_PAGE_MESSAGES: usize = 64;
/// The most bytes of them.
pub const MAX_PAGE_LEN: usize = 256 * KIB;
/// The most other events that wait. What starts and ends activities and the
/// plugin itself has a place beside them.
pub const MAX_EVENTS: usize = 1024;
/// The most pages one plugin has open. With [`MAX_PAGE_LEN`] it bounds what
/// waits of all of them to 128 MiB.
pub const MAX_VIEWS: usize = 512;
/// How long a plugin takes nothing while something waits before it counts as
/// hanging.
pub const HANGING: Duration = Duration::from_secs(30);
/// How long it has after `stopping`.
pub const STOPPING: Duration = Duration::from_secs(5);
/// The waits before a plugin that failed is started again. The last one stays.
pub const RESTART_DELAYS: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(300),
];
/// After this long without a failure the waits begin anew.
pub const RESTARTS_FORGOTTEN: Duration = Duration::from_secs(3600);

// Section 4.3: files.

/// The most bytes of a path in a call. The systems have bounds of their own,
/// of which that of macOS is the smallest, 1,024 with the end.
pub const MAX_PATH_LEN: usize = 1000;
/// The most files, folders and links of a plugin.
pub const MAX_FILES: u64 = 10_000;
/// In how many folders a folder of a plugin lies at most, that of the plugin
/// included: `a/b` is two deep.
pub const MAX_FOLDER_DEPTH: usize = 32;
/// The most files, folders and links in a folder that is moved further in, all
/// of which are looked at.
pub const MAX_MOVED_ENTRIES: u64 = 1000;
/// The most files and folders a plugin has open at a time.
pub const MAX_OPEN_FILES: usize = 64;
/// How many of them each plugin that runs can have open whatever the others do.
pub const KEPT_OPEN_FILES: usize = 8;
/// The files and folders all plugins together have open without another value.
/// Linux gives a server 1,024 without being asked for more.
pub const DEFAULT_ALL_OPEN_FILES: u32 = 512;
/// What has to stay free on the disk. Below it no plugin writes.
pub const MIN_FREE_DISK: u64 = 1024 * MIB as u64;
/// How long what the disk said about its free space holds. What was promised
/// since then is taken off.
pub const FREE_DISK_KNOWN: Duration = Duration::from_secs(1);
/// The most bytes of a file that are written or read in one step.
pub const FILE_STEP: usize = 64 * KIB;

// Section 4.3: memory and what is held for a plugin.

/// The memory of all plugins together without another value, in MiB.
pub const DEFAULT_ALL_MEMORY_MB: u32 = 1024;
/// The files of all plugins together without another value, in MiB.
pub const DEFAULT_ALL_DISK_MB: u32 = 4096;
/// The most bytes the host holds for a plugin beside its memory.
pub const MAX_HELD_LEN: usize = 16 * MIB;
/// The most entries in the list wasmtime keeps of tasks, streams, futures and
/// the sets they are waited for in. It counts them together: a task that waits
/// for something is two to four of them, so that this is about 256 tasks.
/// Whoever goes beyond is ended.
pub const MAX_TASK_ENTRIES: usize = 1024;
/// The most descriptors, streams and timers of WASI that are there at a time.
pub const MAX_RESOURCES: usize = 1024;
/// The most handles inside of a component, those of its own resources
/// included.
pub const MAX_HANDLES: usize = 16 * KIB;
/// The most bytes of lists and texts one call hands over.
pub const MAX_CALL_LEN: usize = 2 * MIB;
/// The most random bytes one call gives.
pub const MAX_RANDOM_LEN: u64 = MIB as u64;
/// The stack of the code of a plugin.
pub const CODE_STACK: usize = 256 * KIB;
/// The stack of a task that stands still in a call, with [`CODE_STACK`] in it.
pub const TASK_STACK: usize = 512 * KIB;
/// What an element of a table takes.
pub const TABLE_ELEMENT_LEN: usize = 16;

// Section 4.3: the processor.

/// How much of its share a plugin saves up.
pub const SAVED: Duration = Duration::from_secs(1);
/// How long a plugin that used up its share waits for a new one.
pub const REST: Duration = Duration::from_millis(100);
/// How long a plugin keeps its place among those that wait for the machine
/// without asking again. It asks at least every [`REST`].
pub const PLACE_KEPT: Duration = Duration::from_millis(250);
/// How long code runs before it has to ask for more.
pub const SLICE: Duration = Duration::from_millis(10);

// Section 4.2 and 4.3: the log.

/// The most bytes of a line.
pub const MAX_LOG_LINE: usize = KIB;
/// The most lines in [`LOG_WINDOW`].
pub const MAX_LOG_LINES: u32 = 100;
/// See [`MAX_LOG_LINES`].
pub const LOG_WINDOW: Duration = Duration::from_secs(60);
/// The most bytes that are kept of one plugin.
pub const MAX_LOG_LEN: usize = MIB;

// Section 4.3: what a plugin says to people.

/// The largest message to a page.
pub const MAX_MESSAGE_LEN: usize = 64 * KIB;
/// The time between two status lines of an activity.
pub const STATUS_EVERY: Duration = Duration::from_secs(1);
/// The most characters of a status line, and of an argument of one.
pub const MAX_STATUS_CHARS: usize = 128;
/// The most arguments of a status line.
pub const MAX_STATUS_ARGUMENTS: usize = 8;
/// The largest picture, in bytes.
pub const MAX_PICTURE_LEN: usize = 512 * KIB;
/// The most pixels on a side of one.
pub const MAX_PICTURE_SIDE: u32 = 1024;
/// The most characters of its name.
pub const MAX_PICTURE_NAME: usize = 128;
/// The most pictures of an activity.
pub const MAX_PICTURES: usize = 64;
/// The most bytes of the pictures of a plugin. They count to its memory.
pub const MAX_PICTURES_LEN: usize = 32 * MIB;
/// How many pictures a second a plugin may give.
pub const PICTURES_A_SECOND: u32 = 4;
/// How many it may give at once.
pub const PICTURES_AT_ONCE: u32 = 64;
/// The most bytes of the reason a plugin gives for its end.
pub const MAX_REASON_LEN: usize = KIB;

/// The most bytes of a plugin after it was compiled. The host keeps them beside
/// its memory for as long as it is there.
pub const MAX_COMPILED_LEN: usize = 48 * MIB;
/// Plugins that wait for the compiler beside the one it works on. Whoever
/// comes later waits without handing over the code.
pub const WAITING_FOR_COMPILER: usize = 1;
