//! The bounds of the pages of plugins that the engine runs
//! (`docs/architecture/21-plugins.md` section 5.6). What a page may hold and
//! say is in `parties_plugin_api::limits` and in `parties-plugin-host`, and
//! what its link to the plugin holds in [`pages`](super::pages).
//!
//! | Bound | What happens when it is reached |
//! |---|---|
//! | [`MAX_OPEN_PAGES`](super::MAX_OPEN_PAGES), [`MAX_PLUGIN_PAGES`] | One more of a session, or of all of them, is refused with [`RunPageError::TooMany`](crate::RunPageError::TooMany). Those that are still ending count |
//! | [`MAX_WAITING_SOUNDS`] | A sound is left out: one that is late is not worth hearing |
//! | [`MAX_KEPT_SOUNDS_LEN`] | A sound for which there is no room beside those of all other pages is read anew each time it is asked for |
//! | [`UNSEEN_SOUND_EVERY`] | A page nobody sees asks for another sound sooner: it is left out |
//! | [`MAX_GIVEN_PICTURES_LEN`] | A picture of a plugin that does not fit beside those of all other pages is as one that is not there. A page has those it names, 64 of 512 KiB at most, and what is not freed yet counts |
//! | [`MAX_GIVEN_PICTURES_LEN_OF_SESSION`] | The same for the pages of one session, so that no party takes the room of the others |
//! | [`PAGE_PICTURE_AGAIN_AFTER`] | A page asks again for one picture that found no room in this time, and only when there is room for it. One that is not shown meanwhile waits for its turn all the same, for as long as the server remembers that it was asked for |
//! | [`PAGE_PLACE_WITHIN`] | An update for whose parts there is no place by then, although all pages let go of what they had, ends the page ([`PartError::TooMany`](crate::PartError::TooMany)) |
//! | [`MAX_PAGE_ATTEMPTS`](super::MAX_PAGE_ATTEMPTS), [`PAGE_STAYED`](super::PAGE_STAYED) | A plugin that was updated so often while its page was open, or was gone so often before its parts were there, loses the page ([`PluginPageEnd::GaveUp`](crate::PluginPageEnd::GaveUp)). A page that stayed open for the second has all of them again |
//! | [`PAGE_ACTIVITY_WITHIN`] | A page of an activity the session has not heard of by then is over ([`PluginPageEnd::NotFound`](crate::PluginPageEnd::NotFound)) |
//! | [`PAGE_END_WITHIN`] | The end of a page has the reason it seemed to have, when nothing says more by then |
//! | [`MAX_PAGE_NOTES`] | Further notes in the folder are not looked at |
//! | [`MAX_WANTED_PAGE_CODES`] | Of so many codes the engine remembers that the person wants them although Parties ended with them. The one they said it of first is asked about again |
//! | [`PAGE_NOTES_TIMEOUT`] | A disk that takes longer is not waited for: the page opens without a note, or is over while its note is still taken away |
//! | [`PAGE_DISK_WORK_AT_ONCE`] | So many threads work on the notes. While the disk holds all of them nothing else is asked of it but to take away the notes there are |

use core::time::Duration;

/// How many pages of plugins run at once in all sessions together.
pub const MAX_PLUGIN_PAGES: usize = 16;

/// How many sounds of a page wait for whoever plays them.
pub const MAX_WAITING_SOUNDS: usize = 4;

/// The most bytes of sounds that were read and are kept for when a page asks for
/// them again, for all pages together: fourteen of the longest. Those that wait or
/// play are bounded by their number.
pub const MAX_KEPT_SOUNDS_LEN: usize = 8 * 1024 * 1024;

/// A page that nobody sees has one sound in this time.
pub const UNSEEN_SOUND_EVERY: Duration = Duration::from_secs(10);

/// The most bytes of pictures that plugins gave their activities, for all pages
/// together.
pub const MAX_GIVEN_PICTURES_LEN: usize = 64 * 1024 * 1024;

/// The same for the pages of one session: half of it.
pub const MAX_GIVEN_PICTURES_LEN_OF_SESSION: usize = MAX_GIVEN_PICTURES_LEN / 2;

/// How long a page waits before it asks again for a picture that found no room,
/// and then before the next one. The longest has 512 KiB, so one that finds no
/// room again and again takes a MiB a second.
pub const PAGE_PICTURE_AGAIN_AFTER: Duration = Duration::from_millis(500);

/// How long an update waits for a place for its parts, which other pages of the
/// same plugin are about to leave.
pub const PAGE_PLACE_WITHIN: Duration = Duration::from_secs(5);

/// How often a page that is fetched says how much is there.
pub const PAGE_PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// How long a page waits for the news that its activity is there: the answer to
/// whoever started it may come before.
pub const PAGE_ACTIVITY_WITHIN: Duration = Duration::from_secs(2);

/// How long a page that is over waits for what says more than its stream did:
/// that the member was removed, or that the plugin was turned off.
pub const PAGE_END_WITHIN: Duration = Duration::from_millis(500);

/// How many notes in the folder of the notes are looked at. A client that ends
/// leaves one for each different code it had, which are a few.
pub const MAX_PAGE_NOTES: usize = 256;

/// How many codes the engine remembers of those the person wants although
/// Parties ended while it had them. For each somebody answered a question.
pub const MAX_WANTED_PAGE_CODES: usize = 64;

/// How long anybody waits for the disk to look for a note, to write one or to
/// take one away.
pub const PAGE_NOTES_TIMEOUT: Duration = Duration::from_secs(5);

/// How many threads work on the notes at once.
pub const PAGE_DISK_WORK_AT_ONCE: usize = 4;
