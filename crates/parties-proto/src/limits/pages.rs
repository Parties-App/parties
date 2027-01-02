//! The bounds of the pages of plugins on the wire (21 sections 4.3 and 6).

use core::time::Duration;

/// How many pages a connection has open at a time.
pub const MAX_OPEN_PAGES: u64 = 4;

/// The longest tag of a language: as long as RFC 5646 says every program has
/// to be able to keep.
pub const MAX_LANGUAGE_LEN: usize = 35;

/// What a message or a part of a picture counts beside its bytes, wherever
/// what waits or is under way is counted: so that nobody fills the memory with
/// empty ones.
pub const PAGE_FRAME_OVERHEAD: usize = 64;

/// The longest message of a page to its plugin, in bytes.
pub const MAX_PAGE_REQUEST_LEN: usize = 16 * 1024;

/// How many messages of a page the plugin has not taken at most.
pub const MAX_PAGE_MESSAGES: usize = 64;

/// How many bytes they have at most.
pub const MAX_PAGE_LEN: usize = 256 * 1024;

/// How many messages a second all pages of a member together send in the long
/// run.
pub const PAGE_MESSAGES_A_SECOND: u32 = 40;

/// How many they send at once after a quiet time.
pub const PAGE_MESSAGES_AT_ONCE: u32 = 80;

/// The longest message of a plugin to a page, in bytes.
pub const MAX_PAGE_MESSAGE_LEN: usize = 64 * 1024;

/// How much of what a server sent a page has not taken at most, in bytes with
/// [`PAGE_FRAME_OVERHEAD`]. The rest waits at the server, so that what is under
/// way to four pages holds up neither the control stream nor a video.
pub const PAGE_WINDOW: usize = 256 * 1024;

/// How much of it there may be when a part of a picture follows: a message
/// never waits for more than this.
pub const PAGE_PICTURE_WINDOW: usize = 4 * (PAGE_PICTURE_PART_LEN + PAGE_FRAME_OVERHEAD);

/// A page says what it took as soon as it is this much. With less it may keep
/// it to itself, for neither window is ever closed by that.
pub const PAGE_TAKEN_AT_LEAST: usize = 32 * 1024;

/// How many bytes of a picture a frame has at most.
pub const PAGE_PICTURE_PART_LEN: usize = 16 * 1024;

/// The largest picture of an activity, in bytes.
pub const MAX_PAGE_PICTURE_LEN: usize = 512 * 1024;

/// The most pixels on a side of it.
pub const MAX_PAGE_PICTURE_SIDE: u32 = 1024;

/// The most bytes of the pictures of all activities of a plugin.
pub const MAX_PAGE_PICTURES_LEN: usize = 32 * 1024 * 1024;

/// The most characters of its name.
pub const MAX_PAGE_PICTURE_NAME: usize = 128;

/// How many pictures an activity has at most, and of how many a page hears:
/// those it asked for last.
pub const MAX_PAGE_PICTURES: usize = 64;

/// How often a second a page asks for a picture in the long run. At once it asks
/// for no more than it hears of, [`MAX_PAGE_PICTURES`].
pub const PAGE_PICTURES_ASKED_A_SECOND: u32 = 40;

/// How many frames with neither a message nor the name of a picture a page
/// sends in a second. A client that says what it took as late as it may stays
/// far below this, and a server ends the page of one that does not.
pub const PAGE_FRAMES_A_SECOND: u32 = 50;

/// How many of them at once: a network may keep them and hand them over
/// together.
pub const PAGE_FRAMES_AT_ONCE: u32 = 200;

/// How often a server tells a page the time.
pub const PAGE_TIME_EVERY: Duration = Duration::from_secs(30);

/// What a frame has beside a message or a part of a picture at most: numbers,
/// and the name of the picture.
const PAGE_FIELDS_LEN: usize = 32 + 4 * MAX_PAGE_PICTURE_NAME;

/// The longest frame of a client on the stream of a page.
pub const MAX_PAGE_CLIENT_FRAME_LEN: usize = MAX_PAGE_REQUEST_LEN + PAGE_FIELDS_LEN;

/// The longest frame of a server on it.
pub const MAX_PAGE_SERVER_FRAME_LEN: usize = MAX_PAGE_MESSAGE_LEN + PAGE_FIELDS_LEN;

// Whatever a page keeps to itself, a part of a picture and the longest message
// still fit.
const _: () = {
    let part = PAGE_PICTURE_PART_LEN + PAGE_FRAME_OVERHEAD;
    let message = MAX_PAGE_MESSAGE_LEN + PAGE_FRAME_OVERHEAD;
    assert!(PAGE_TAKEN_AT_LEAST + part <= PAGE_PICTURE_WINDOW);
    assert!(PAGE_TAKEN_AT_LEAST + PAGE_PICTURE_WINDOW + message <= PAGE_WINDOW);
};
