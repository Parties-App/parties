//! The bounds of the open pages of plugins
//! (`docs/architecture/21-plugins.md` section 6). What each side may send is
//! in `parties_proto::limits`, for the server counts the same.
//!
//! | Bound | What happens when it is reached |
//! |---|---|
//! | [`MAX_OPEN_PAGES`] | One more is refused with [`OpenPageError::TooMany`](crate::OpenPageError::TooMany) |
//! | [`PAGE_WINDOW`](parties_proto::limits::PAGE_WINDOW), [`PAGE_PICTURE_WINDOW`](parties_proto::limits::PAGE_PICTURE_WINDOW) | A server that sends more than was taken by the reader of the page is at fault: the page is over ([`PageOver::ServerFault`](crate::PageOver::ServerFault)). So much waits for the reader, copied out of what was read; beside it the names of pictures, a little over half a MiB when a server answers with nothing else, those of the pictures the page wants, and the picture that is put together, [`MAX_PAGE_PICTURE_LEN`](parties_proto::limits::MAX_PAGE_PICTURE_LEN) |
//! | [`MAX_PAGE_MESSAGES`](parties_proto::limits::MAX_PAGE_MESSAGES), [`MAX_PAGE_LEN`](parties_proto::limits::MAX_PAGE_LEN) | A message is refused with [`NotSent::NoRoom`](crate::NotSent::NoRoom) until the plugin took some |
//! | [`PAGE_MESSAGES_A_SECOND`](parties_proto::limits::PAGE_MESSAGES_A_SECOND), [`PAGE_MESSAGES_AT_ONCE`](parties_proto::limits::PAGE_MESSAGES_AT_ONCE) | A message is refused with [`NotSent::TooOften`](crate::NotSent::TooOften). All pages of a session share them, whatever connection they were on |
//! | [`MAX_PAGE_PICTURES`](parties_proto::limits::MAX_PAGE_PICTURES) | A page that wants one more forgets the one it asked for longest ago, and gets nothing of a picture that is not among them |
//! | [`PAGE_PICTURES_ASKED_A_SECOND`](parties_proto::limits::PAGE_PICTURES_ASKED_A_SECOND) | The server is asked for the next one later. As many as a page may want go at once on every stream |
//! | [`PAGE_FRAMES_A_SECOND`](parties_proto::limits::PAGE_FRAMES_A_SECOND), [`PAGE_FRAMES_AT_ONCE`](parties_proto::limits::PAGE_FRAMES_AT_ONCE) | More frames of the server that nothing else counts (the time, and kinds a later version added) are its fault too |
//! | [`PAGE_OPEN_TIMEOUT`] | A page the server says nothing about in this time is asked for again |
//! | [`PAGE_RETRY_MIN`], [`PAGE_RETRY_MAX`] | The first wait before a page is opened again, twice as long each time, and the longest |
//! | [`MAX_PAGE_ATTEMPTS`], [`PAGE_STAYED`] | A page that was opened again so often is over ([`PageOver::GaveUp`](crate::PageOver::GaveUp)). One that stayed open for the second has all attempts again. The first time on a new connection is none of them |
//! | [`PAGE_CLOSE_TIMEOUT`] | A page that is closed has this long to hand over what it said. Nobody waits for its stream after that |
//! | [`MAX_PARTY_TIME_MS`] | A time beyond it is none, and is passed over |
//! | [`PARTY_TIMES_KEPT`] | An older time of the party no longer counts |

use core::time::Duration;

/// How many pages a session has open at once.
pub const MAX_OPEN_PAGES: usize = parties_proto::limits::MAX_OPEN_PAGES as usize;

/// How long a server may take to say that a page is open, or why not.
pub const PAGE_OPEN_TIMEOUT: Duration = Duration::from_secs(10);

/// The first wait before a page is opened again.
pub const PAGE_RETRY_MIN: Duration = Duration::from_millis(250);

/// The longest wait before a page is opened again.
pub const PAGE_RETRY_MAX: Duration = Duration::from_secs(30);

/// How often a page is opened again before it is given up: over a minute of
/// waiting, with waits that double.
pub const MAX_PAGE_ATTEMPTS: u32 = 8;

/// How long a page has to stay open to be one that works. It is longer than
/// the half minute after which a server ends a page nobody reads, or such a
/// page would be opened again for ever.
pub const PAGE_STAYED: Duration = Duration::from_secs(5 * 60);

/// How long a page that was closed may take to hand over what it said, and the
/// server to end its side. A server that no longer takes anything from an open
/// page has as long to say why.
pub const PAGE_CLOSE_TIMEOUT: Duration = Duration::from_secs(10);

/// The last moment of the year 9999, in milliseconds since the Unix epoch.
pub const MAX_PARTY_TIME_MS: u64 = 253_402_300_799_999;

/// How many of the last times a server told are looked at: the one that was
/// held up least on its way says most.
pub const PARTY_TIMES_KEPT: usize = 8;
