//! Every bound for a running plugin, with the section of
//! docs/architecture/21-plugins.md it comes from. What a manifest may ask for
//! is in [`parties_plugin_api::limits`].

use std::time::Duration;

use parties_plugin_api::limits::MAX_CONNECTIONS;
pub use parties_plugin_api::limits::MAX_PAGE_MEMORY_MB;
// The clients hold these as well: messages of a page to its plugin and back,
// and pictures.
pub use parties_proto::limits::{
    MAX_PAGE_LEN, MAX_PAGE_MESSAGE_LEN, MAX_PAGE_MESSAGES, MAX_PAGE_PICTURE_LEN,
    MAX_PAGE_PICTURE_NAME, MAX_PAGE_PICTURES, MAX_PAGE_REQUEST_LEN,
};

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;

// Section 4.1: the queues.

/// The most other events that wait. What starts and ends activities and the
/// plugin itself has a place beside them.
pub const MAX_EVENTS: usize = 1024;
/// The most who came or went that are remembered beyond that, each with where
/// they are now. Were there more, the plugin is told to ask who is where.
pub const MAX_LATE_PEOPLE: usize = 1024;
/// How many activities are over and unheard of by the plugin when no other
/// begins until it took one. More can wait: those that ran by then end too, at
/// most `parties_plugin_api::limits::MAX_ACTIVITIES`.
pub const MAX_ENDS_UNHEARD: usize = 64;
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
/// The files, folders and connections all plugins together have open without
/// another value. Linux gives a server 1,024 without being asked for more.
pub const DEFAULT_ALL_OPEN_FILES: u32 = 512;
/// What has to stay free on the disk. Below it no plugin writes.
pub const MIN_FREE_DISK: u64 = 1024 * MIB as u64;
/// How long what the disk said about its free space holds. What was promised
/// since then is taken off.
pub const FREE_DISK_KNOWN: Duration = Duration::from_secs(1);
/// The most bytes of a file that are written or read in one step.
pub const FILE_STEP: usize = 64 * KIB;

// Section 4.2: the network.

/// How long the answer of the system about its own networks holds.
pub const OWN_NETWORKS_KNOWN: Duration = Duration::from_secs(60);
/// The most addresses the machine may have. With more nobody looks at them
/// all for every connection, and plugins have no network.
pub const MAX_OWN_NETWORKS: usize = 1024;
/// How long a socket may go to an address after a name led to it.
pub const NAME_KNOWN: Duration = Duration::from_secs(300);
/// The most names that are remembered for that.
pub const MAX_KNOWN_NAMES: usize = 256;
/// The most addresses of a name.
pub const MAX_ADDRESSES: usize = 32;
/// The most names of a plugin that are looked up at the same time. Others
/// wait.
pub const MAX_LOOKUPS: usize = 4;
/// The most of all plugins together. Each is a thread, which stays until the
/// system has answered.
pub const MAX_ALL_LOOKUPS: usize = 64;

// Section 4.3: the network.

/// What a plugin receives, in Mbit/s.
pub const PLUGIN_IN_MBIT: u32 = 32;
/// What it sends.
pub const PLUGIN_OUT_MBIT: u32 = 8;
/// What all plugins together receive without another value, in Mbit/s.
pub const DEFAULT_ALL_IN_MBIT: u32 = 128;
/// What they send.
pub const DEFAULT_ALL_OUT_MBIT: u32 = 32;
/// How much of a line can be saved up.
pub const TRAFFIC_SAVED: Duration = Duration::from_millis(250);
/// The most bytes of a connection that are sent or received in one step, and
/// what waits here when the system does not take them at once.
pub const NETWORK_STEP: usize = 64 * KIB;
/// What the system keeps of a socket in each direction. To somebody a tenth of
/// a second away that lets through about 6 Mbit/s over one connection.
pub const SOCKET_BUFFER: usize = 72 * KIB;
/// What an attempt to connect counts as sent. The packets for it are smaller;
/// this keeps a plugin from making 256 a second.
pub const CONNECTION_COST: usize = 4 * KIB;
/// What a datagram counts beside its bytes, for what is around it on the way.
pub const DATAGRAM_COST: usize = 64;
/// The most bytes of a datagram: what fits into one of IPv4.
pub const MAX_DATAGRAM_LEN: usize = 65_507;
/// The most bytes of datagrams of a socket that wait for their turn, with
/// [`DATAGRAM_COST`] for each: two of the largest. WASI 0.3 hands over each
/// before it waits.
pub const MAX_WAITING_DATAGRAMS_LEN: usize = 2 * (MAX_DATAGRAM_LEN + DATAGRAM_COST);
/// The most datagrams one call of WASI 0.2 sends or receives.
pub const MAX_DATAGRAMS: usize = 16;
/// The most connections that wait to be accepted. They are with the system
/// and count to nobody.
pub const MAX_BACKLOG: u32 = 8;
/// How long nobody is accepted after there was no place for them.
pub const ACCEPT_AGAIN: Duration = Duration::from_millis(100);
/// How long bytes are still sent after the plugin let go of the stream it
/// wrote them to, or of its request: of the answer and of what became of it.
pub const SENT_BEHIND: Duration = Duration::from_secs(10);
/// How long a write waits before it is tried again, when the system has no
/// memory left for the network. The socket cannot tell when there is some.
pub const SHORTAGE_PAUSE: Duration = Duration::from_millis(50);
/// What HTTP keeps of a connection in each direction. The headers of an answer
/// have to fit into it.
pub const WEB_BUFFER: usize = 16 * KIB;
/// The most bytes of a body that a request gives away in one step.
pub const WEB_STEP: usize = 8 * KIB;
/// The most bytes that wait to be sent behind the encryption.
pub const SECRET_BUFFER: usize = 16 * KIB;
/// The most bytes of a set of headers a plugin makes, as wasmtime counts them:
/// each name has 32 beside its letters, and each value 40.
pub const MAX_WEB_FIELDS_LEN: usize = 8 * KIB;
/// The most bytes of the path of a request, with what is asked behind it.
pub const MAX_WEB_PATH_LEN: usize = 8 * KIB;
/// The most bytes of the host of a request, with its port: a name has 253.
pub const MAX_WEB_HOST_LEN: usize = 259;
/// The most letters of a method nobody knows.
pub const MAX_WEB_METHOD_LEN: usize = 32;
/// The most requests, answers and sets of headers that are there at a time.
/// Whoever goes beyond is ended.
pub const MAX_WEB_RESOURCES: usize = 256;
/// How long a request may take to be connected.
pub const WEB_CONNECTING: Duration = Duration::from_secs(30);
/// How long the other side may be silent before the answer and in it, and how
/// long it may take nothing of what is sent.
pub const WEB_SILENCE: Duration = Duration::from_secs(600);

/// What a set of headers takes in memory when it was filled with as many names
/// as fit into [`MAX_WEB_FIELDS_LEN`], emptied, and filled with values of one
/// name: the tables for both stay. The longest path is in it.
const FIELDS_MEMORY: usize = 53 * KIB;
/// What encryption takes for a connection: a record that comes in, what was in
/// it, one that goes, and the keys.
const SECRET_MEMORY: usize = 48 * KIB + SECRET_BUFFER;
/// What comes over a connection of HTTP: what is read, a piece on its way to
/// the plugin, and one it took a part of. Each holds on to the buffer it was
/// read into, which can be twice as large.
const WEB_IN_MEMORY: usize = 3 * 2 * WEB_BUFFER;
/// What goes over it: what is written, which grows by doubling, and a piece
/// behind that.
const WEB_OUT_MEMORY: usize = 2 * WEB_BUFFER + WEB_STEP;
/// What the exchange itself takes: how far it is, its clocks and its task.
const EXCHANGE_MEMORY: usize = 4 * KIB;
/// The most memory this process has for a connection. HTTPS takes the most,
/// with the headers of the request, or those that come behind its body.
pub const CONNECTION_MEMORY: usize =
    WEB_IN_MEMORY + WEB_OUT_MEMORY + SECRET_MEMORY + FIELDS_MEMORY + EXCHANGE_MEMORY;
/// The most memory of a request, an answer or a set of headers. The headers of
/// an answer may be as long as [`WEB_BUFFER`]: about 51 KiB were measured for
/// each further one, and 64 KiB for one with what is there only once.
pub const WEB_RESOURCE_MEMORY: usize = FIELDS_MEMORY;
/// The most memory of a name that is remembered.
const NAME_MEMORY: usize = KIB;
/// The most memory the network of a plugin takes in this process, beside what
/// counts to [`MAX_HELD_LEN`].
pub const NETWORK_MEMORY: usize = MAX_CONNECTIONS as usize * CONNECTION_MEMORY
    + MAX_WEB_RESOURCES * WEB_RESOURCE_MEMORY
    + MAX_KNOWN_NAMES * NAME_MEMORY;
/// The same with what the system keeps of the connections.
pub const ALL_NETWORK_MEMORY: usize = NETWORK_MEMORY + MAX_CONNECTIONS as usize * 2 * SOCKET_BUFFER;

const _: () = {
    assert!(ALL_NETWORK_MEMORY <= 64 * MIB);
    // Other sockets take less than one of HTTPS.
    assert!(MAX_WAITING_DATAGRAMS_LEN <= CONNECTION_MEMORY);
    assert!(NETWORK_STEP <= CONNECTION_MEMORY);
};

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

// Section 5.2: the client part behind a page. What a page may hold is in
// `parties_plugin_api::limits`.

/// The most pages of a client that are open at a time, those included that are
/// still ending. With [`MAX_PAGE_MEMORY_MB`] they take 512 MiB at the worst.
pub const MAX_HOST_PAGES: usize = 16;
/// The most bytes of all client parts of a host after they were compiled.
pub const MAX_CLIENTS_COMPILED_LEN: usize = 256 * MIB;
/// How long one of them may wait for the compiler, and how long it may take
/// it. Whoever asked is told then; the compiler itself cannot be stopped.
pub const COMPILING_CLIENT: Duration = Duration::from_secs(20);
/// A turn with the compiler that comes within this is no wait worth a word.
pub const COMPILER_TURN_SOON: Duration = Duration::from_millis(50);
/// The share of a page of the processor, in percent of one core.
pub const PAGE_PROCESSOR_PERCENT: u32 = 25;
/// How long a page takes for one call. It is counted in [`SLICE`]s, and is as
/// much longer as they are: about 170 ms on Windows.
pub const PAGE_CALL: Duration = Duration::from_millis(100);
/// The same for its start and the first `update` together: about 3.1 s on
/// Windows.
pub const PAGE_FIRST_CALL: Duration = Duration::from_secs(2);
/// The time from one page to the next: 30 a second.
pub const PAGE_EVERY: Duration = Duration::from_nanos(1_000_000_000_u64.div_ceil(30));
/// The shortest time after which a page is woken.
pub const WAKE_AFTER_AT_LEAST: Duration = Duration::from_millis(33);
/// How many sounds a second a page asks for, and how many at once. No more of
/// them wait either: one that is late is not worth hearing.
pub const PAGE_SOUNDS_A_SECOND: usize = 4;
/// With so many pages that break a rule it is closed.
pub const MAX_PAGE_FAULTS: u32 = 10;
/// How many things a person did wait for the page at most.
pub const MAX_PAGE_ACTIONS: usize = 64;

// Section 4.3: the processor.

/// How much of its share a plugin saves up.
pub const SAVED: Duration = Duration::from_secs(1);
/// How long a plugin that used up its share waits for a new one.
pub const REST: Duration = Duration::from_millis(100);
/// How long a plugin keeps its place among those that wait for the machine
/// without asking again. It asks at least every [`REST`].
pub const PLACE_KEPT: Duration = Duration::from_millis(250);
/// How long code runs before it has to ask for more. It lasts until the clock
/// has woken: on Windows, which wakes threads 64 times a second, about 15.6 ms.
pub const SLICE: Duration = Duration::from_millis(10);

// Section 4.2 and 4.3: the log. The longest line of it is
// `parties_proto::limits::MAX_PLUGIN_LOG_LINE_LEN`, because whoever reads the
// log over the network refuses a longer one.

/// The most lines in [`LOG_WINDOW`].
pub const MAX_LOG_LINES: u32 = 100;
/// See [`MAX_LOG_LINES`].
pub const LOG_WINDOW: Duration = Duration::from_secs(60);
/// The most bytes that are kept of one plugin.
pub const MAX_LOG_LEN: usize = MIB;

// Section 4.3: what a plugin says to people.

/// The time between two status lines of an activity.
pub const STATUS_EVERY: Duration = Duration::from_secs(1);
/// The bytes of status lines a plugin may show in a second, all its activities
/// together: 64 kbit/s for each client. So all of them can change their line
/// once a second as long as it has about 64 bytes.
pub const STATUS_LEN_A_SECOND: u32 = 8 * 1024;
/// What it may save up of them. The longest line, which has some 6.5 KiB, fits
/// twice.
pub const STATUS_LEN_AT_ONCE: u32 = 16 * 1024;
/// What each line counts beside its own length, for what is around it on its
/// way.
pub const STATUS_OVERHEAD: u32 = 64;
/// The most activities a plugin starts by itself in [`STARTS_IN`], those the
/// server refuses included. It ends no more than were started.
pub const MAX_STARTS: usize = 10;
/// See [`MAX_STARTS`].
pub const STARTS_IN: Duration = Duration::from_secs(10);
/// The most pixels on a side of one.
pub const MAX_PICTURE_SIDE: u32 = 1024;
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

// Sections 4.3 and 6.4: commands, chat and sound.

/// How long a plugin has to answer a command.
pub const ANSWERING: Duration = Duration::from_secs(10);
/// The most commands that wait for an answer: as many as events may.
pub const MAX_OPEN_COMMANDS: usize = MAX_EVENTS;
/// The most messages a plugin posts or deletes in [`POSTS_IN`].
pub const MAX_POSTS: usize = 10;
/// See [`MAX_POSTS`].
pub const POSTS_IN: Duration = Duration::from_secs(10);
/// The samples of a second, for each channel.
pub const SOUND_HERTZ: u32 = 48_000;
/// The length of a frame.
pub const FRAME: Duration = Duration::from_millis(20);
/// The samples of a frame, for each channel.
pub const FRAME_SAMPLES: usize = 960;
/// How much of a sound waits here at most.
pub const SOUND_AHEAD: Duration = Duration::from_secs(2);
/// How far behind its time a sound makes up for it. One that is further behind
/// goes on from where it is.
pub const MAX_SOUND_BEHIND: Duration = Duration::from_millis(100);
/// The most sounds that play or whose end the plugin has not heard of.
pub const MAX_SOUNDS_TOLD: usize = 128;
