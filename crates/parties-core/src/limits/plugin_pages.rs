//! The bounds of the pages of plugins that the engine runs
//! (`docs/architecture/21-plugins.md` section 5.6). What a page may hold and
//! say is in `parties_plugin_api::limits` and in `parties-plugin-host`, and
//! what its link to the plugin holds in [`pages`](super::pages).
//!
//! | Bound | What happens when it is reached |
//! |---|---|
//! | [`MAX_OPEN_PAGES`](super::MAX_OPEN_PAGES), [`MAX_PLUGIN_PAGES`] | One more of a session, or of all of them, is refused with [`RunPageError::TooMany`](crate::RunPageError::TooMany). Those that are still ending count |
//! | [`MAX_WAITING_SOUNDS`] | A sound is left out: one that is late is not worth hearing |
//! | [`MAX_GIVEN_PICTURES_LEN`] | A picture of a plugin that does not fit beside those of all other pages is as one that is not there. A page has those it names, 64 of 512 KiB at most, and what is not freed yet counts |
//! | [`MAX_PAGE_ATTEMPTS`](super::MAX_PAGE_ATTEMPTS), [`PAGE_STAYED`](super::PAGE_STAYED) | A plugin that was updated so often while its page was open, or was gone so often before its parts were there, loses the page ([`PluginPageEnd::GaveUp`](crate::PluginPageEnd::GaveUp)). A page that stayed open for the second has all of them again |
//! | [`PAGE_ACTIVITY_WITHIN`] | A page of an activity the session has not heard of by then is over ([`PluginPageEnd::NotFound`](crate::PluginPageEnd::NotFound)) |
//! | [`PAGE_END_WITHIN`] | The end of a page has the reason it seemed to have, when nothing says more by then |
//! | [`MAX_PAGE_NOTES`] | Further notes in the folder are not looked at |
//! | [`PAGE_NOTES_TIMEOUT`] | A disk that takes longer is not waited for: the page opens without a note |

use core::time::Duration;

/// How many pages of plugins run at once in all sessions together.
pub const MAX_PLUGIN_PAGES: usize = 16;

/// How many sounds of a page wait for whoever plays them.
pub const MAX_WAITING_SOUNDS: usize = 4;

/// The most bytes of pictures that plugins gave their activities, for all pages
/// together.
pub const MAX_GIVEN_PICTURES_LEN: usize = 64 * 1024 * 1024;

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

/// How long the disk may take to write or to look for a note.
pub const PAGE_NOTES_TIMEOUT: Duration = Duration::from_secs(5);
