//! The open pages of plugins, as whoever shows them has them
//! (`docs/architecture/21-plugins.md` section 6).
//!
//! A page belongs to an activity and has a stream of its own to the plugin on
//! the server ([`crate::SessionHandle::open_page`]). What the two say to each
//! other are bytes: the engine carries them, puts pictures together, and opens
//! the page again when its end was not meant for good. A page that begins anew
//! says so ([`PageEvent::Began`]), for the plugin then knows nothing of what
//! was said before.
//!
//! The state of a page is a row of the session's state like any other
//! ([`crate::Plugins::pages`]). What arrives on it is not: it waits at the page
//! until [`Page::next`] takes it, and the server sends no more than has room
//! there. A page nobody reads holds up nothing but itself.

mod desk;
mod life;
mod pace;
mod pictures;

use core::fmt;
use std::sync::Arc;

use parties_proto::bytes::Bytes;
pub use parties_proto::plugins::page::ArrivedPicture;
use thiserror::Error;

pub(crate) use self::desk::{Desk, ToWrite};
pub(crate) use self::life::{Known, Life, Next, StreamEnd};
pub(crate) use self::pace::Pace;
use crate::limits::MAX_OPEN_PAGES;

/// The number of a page in its session: no other page of the session ever has
/// it, and it stays when the page begins anew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageId(pub(crate) u64);

impl PageId {
    /// The number.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// An open page as the state of the session has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PageView {
    /// The activity it is of.
    pub activity_id: u64,
    /// How it stands.
    pub state: PageState,
}

/// How a page stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PageState {
    /// It is asked for, or will be in a moment.
    Opening,
    /// The plugin knows it.
    Open,
    /// The plugin does not run. The page opens when it does.
    Waiting,
    /// It is over and does not open again.
    Over(PageOver),
}

/// Why a page is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum PageOver {
    /// There is no such activity: it never was, it is over, or the member does
    /// not see its channel.
    #[error("there is no such activity")]
    NotFound,
    /// The member may not take part in it, or may no longer.
    #[error("the member may not take part")]
    NotAllowed,
    /// The activity ended, or the member no longer sees its channel.
    #[error("the activity ended")]
    Ended,
    /// The plugin has no room for another page, or the server has a reason this
    /// version does not know. The user may try again.
    #[error("the plugin takes no page now")]
    Busy,
    /// It was opened again and again, and never stayed. The user may try again.
    #[error("the page did not stay open")]
    GaveUp,
    /// The server says that this client broke a rule.
    #[error("the server did not take what this client said")]
    Broken,
    /// The server broke a rule.
    #[error("the server broke a rule of the page")]
    ServerFault,
    /// The session is not in the party any more.
    #[error("the session left the party")]
    Left,
    /// It was closed here.
    #[error("the page was closed")]
    Closed,
}

/// Why there is no page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum OpenPageError {
    /// The language is no tag of BCP 47.
    #[error("the language of a page is a tag such as \"en\" or \"pt-BR\"")]
    Language,
    /// The session has as many pages open as it may.
    #[error("{MAX_OPEN_PAGES} pages are open already")]
    TooMany,
    /// The server has no plugins.
    #[error("the server has no plugins")]
    NotOffered,
    /// The session is not connected.
    #[error("the session is not connected")]
    NotConnected,
    /// The session has ended.
    #[error("the session has ended")]
    NoSuchSession,
}

/// Why something was not sent. Nothing of it will be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum NotSent {
    /// The page is not open, or began anew and its reader has not taken
    /// [`PageEvent::Began`] yet.
    #[error("the page is not open")]
    NotOpen,
    /// It is longer than a message may be.
    #[error("the message is too long")]
    TooLong,
    /// The plugin has not taken enough of what was sent before.
    /// [`PageEvent::Room`] says when there is room for this message.
    #[error("the plugin has not taken what was sent before")]
    NoRoom,
    /// Too much was sent in a short time. [`PageEvent::Room`] says when it may
    /// be tried again.
    #[error("too much was sent in a short time")]
    TooOften,
    /// No picture has such a name.
    #[error("no picture has such a name")]
    PictureName,
}

/// What a page hears.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PageEvent {
    /// The page is open, and new to the plugin: this is the first event, and
    /// comes again whenever the page had to be opened again. What was sent or
    /// asked for before does not count any more, and what the plugin said
    /// before and was not taken is gone.
    Began,
    /// A message that was refused with [`NotSent::NoRoom`] or
    /// [`NotSent::TooOften`] would be sent now.
    Room,
    /// The plugin said this.
    Message(Bytes),
    /// A picture that was asked for, or that changed since. None but the last
    /// [`MAX_PAGE_PICTURES`](parties_proto::limits::MAX_PAGE_PICTURES) that
    /// were asked for since the page began: another the server sends is passed
    /// over.
    Picture(ArrivedPicture),
    /// The page is over: the last event.
    Over(PageOver),
}

/// An open page. Dropping it closes the page.
pub struct Page {
    id: PageId,
    activity_id: u64,
    desk: Arc<Desk>,
}

impl fmt::Debug for Page {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Page")
            .field("id", &self.id)
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

impl Page {
    pub(crate) const fn new(id: PageId, activity_id: u64, desk: Arc<Desk>) -> Self {
        Self {
            id,
            activity_id,
            desk,
        }
    }

    /// The number of the page.
    #[must_use]
    pub const fn id(&self) -> PageId {
        self.id
    }

    /// The activity it is of.
    #[must_use]
    pub const fn activity_id(&self) -> u64 {
        self.activity_id
    }

    /// How it stands right now.
    #[must_use]
    pub fn state(&self) -> PageState {
        self.desk.state()
    }

    /// Says something to the plugin, behind what was sent before. It is on its
    /// way when this returns, unless the page has to be opened again first:
    /// then the plugin may never have heard it.
    ///
    /// # Errors
    ///
    /// [`NotSent`], and nothing of it is sent.
    pub fn send(&self, message: &[u8]) -> Result<(), NotSent> {
        self.desk.send(message)
    }

    /// Asks for a picture of the plugin. It comes as [`PageEvent::Picture`],
    /// and again whenever it changes. A page that begins anew
    /// ([`PageEvent::Began`]) asks anew.
    ///
    /// So many a page may want at once as it likes: the server is asked for
    /// them as fast as it allows, without anything to do here. It remembers
    /// the last [`MAX_PAGE_PICTURES`](parties_proto::limits::MAX_PAGE_PICTURES),
    /// and so does the page. One more, and the one that was asked for longest
    /// ago is forgotten: nothing more is heard of it, even if it was on its
    /// way.
    ///
    /// # Errors
    ///
    /// [`NotSent::NotOpen`] or [`NotSent::PictureName`], and it is not asked
    /// for.
    pub fn ask_picture(&self, name: &str) -> Result<(), NotSent> {
        self.desk.ask_picture(name)
    }

    /// The next the page hears. `None` once [`PageEvent::Over`] was taken.
    /// Cancel-safe.
    ///
    /// The server may send as much more as is taken here.
    pub async fn next(&mut self) -> Option<PageEvent> {
        self.desk.next().await
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        self.desk.close();
    }
}
