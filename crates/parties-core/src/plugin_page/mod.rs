//! Pages of plugins that run (`docs/architecture/21-plugins.md` section 5.6):
//! the code and the pictures of the plugin are fetched, the code is compiled
//! and runs on a thread of its own, and what it says goes to its server part
//! and back.
//!
//! Whoever draws has a [`PluginPage`]: how it stands, the page it drew last,
//! what differs from the one before, and what else is needed to draw it. What a
//! person does goes in. Nothing is drawn or heard here, and no link opened.
//!
//! It needs the feature `run-plugins`. Without it the same call answers
//! [`RunPageError::NotOnThisDevice`].

mod board;
#[cfg(feature = "run-plugins")]
mod run;

use core::fmt;
use std::sync::Arc;

/// What a page is, and what a person does on it.
pub use parties_plugin_api::page as drawing;
use parties_proto::bytes::Bytes;
use parties_proto::plugins::page::check_open;
use parties_proto::v2::OpenPage;
use thiserror::Error;

use self::board::Board;
use self::drawing::{Action, Difference, Element, Link, Picture, Size};
#[cfg(feature = "run-plugins")]
pub(crate) use self::run::PluginPages;
use crate::parts::PartError;
use crate::pictures::PictureHash;
use crate::session::SessionHandle;
use crate::state::DisconnectReason;

/// Where a page is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct PageContext {
    /// The place it has, in logical pixels.
    pub place: Size,
    /// Fingers rather than a pointer.
    pub touch: bool,
    /// On a dark background.
    pub dark: bool,
    /// The user asked for less motion.
    pub still: bool,
    /// The language of the user, a tag of BCP 47.
    pub language: String,
}

/// Which page is wanted.
#[derive(Clone, Debug, PartialEq)]
pub struct RunPage {
    /// The activity it is of.
    pub activity_id: u64,
    /// Where it is shown.
    pub context: PageContext,
    /// The person was told that Parties ended while this plugin was open
    /// ([`PluginPageEnd::EndedWhileOpen`]), and wants it all the same.
    pub all_the_same: bool,
}

/// Why no page is run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RunPageError {
    /// This client runs no code of plugins.
    #[error("the pages of plugins do not open on this device")]
    NotOnThisDevice,
    /// The language is no tag of BCP 47.
    #[error("the language of a page is a tag such as \"en\" or \"pt-BR\"")]
    Language,
    /// The session, or all of them together, have as many pages as they may.
    #[error("too many pages of plugins are open")]
    TooMany,
    /// The session has ended.
    #[error("the session has ended")]
    NoSuchSession,
}

/// How a page stands. What was drawn last is to stay on show until there is
/// something newer, but it is live, and hears what a person does, only while
/// the page is open.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum PluginPageState {
    /// The code and the pictures are on their way, for the first time or
    /// because the plugin was updated.
    Fetching {
        /// Bytes that came. None did of what was on the disk.
        received: u64,
        /// Bytes there are to come.
        size: u64,
    },
    /// The code is made ready to run.
    Preparing,
    /// The plugin is asked for the page, or does not run at the moment, or the
    /// connection was lost: until the page has drawn itself.
    Connecting,
    /// What is drawn is live.
    Open,
    /// It is over. Nothing of it runs or is kept any more.
    Over(PluginPageEnd),
}

/// Why a page is over.
#[derive(Clone, Debug, PartialEq, Error)]
#[non_exhaustive]
pub enum PluginPageEnd {
    /// It was stopped here, or the engine was.
    #[error("the page was closed")]
    Closed,
    /// The session is not in the party any more: the user left, was removed,
    /// or the party does not come back.
    #[error("the session left the party")]
    Left(DisconnectReason),
    /// There is no such activity, or the member does not see its channel.
    #[error("there is no such activity")]
    NotFound,
    /// The member may not take part in it, or may no longer.
    #[error("the member may not take part")]
    NotAllowed,
    /// The activity ended, or the member no longer sees its channel.
    #[error("the activity ended")]
    ActivityEnded,
    /// The plugin was turned off or removed.
    #[error("the plugin was turned off")]
    PluginEnded,
    /// The plugin has no pages.
    #[error("the plugin has no page")]
    NoPage,
    /// The session has as many pages open as it may, with those that others
    /// than [`SessionHandle::run_page`] opened.
    #[error("too many pages are open")]
    TooMany,
    /// The plugin has no room for another page now. The user may try again.
    #[error("the plugin takes no page now")]
    Busy,
    /// It never stayed open, or the plugin was updated again and again. The
    /// user may try again.
    #[error("the page did not stay open")]
    GaveUp,
    /// The server says that this client broke a rule.
    #[error("the server did not take what this client said")]
    Broken,
    /// The server broke a rule.
    #[error("the server broke a rule of the page")]
    ServerFault,
    /// The code or the pictures could not be had.
    #[error("a part of the plugin is missing: {0}")]
    Part(#[from] PartError),
    /// Parties ended while this code was made ready or a page of it was open,
    /// and so nobody opens it without the word of the person
    /// ([`RunPage::all_the_same`]).
    #[error("Parties ended while this plugin was open")]
    EndedWhileOpen,
    /// The code does not run here.
    #[error("the code of the page does not run: {0}")]
    Code(#[from] CodeFault),
    /// This computer lets no code of a plugin run.
    #[error("no code of a plugin runs on this computer")]
    NotOnThisComputer,
    /// The code did not answer in time.
    #[error("the plugin does not answer")]
    NoAnswer,
    /// The code broke off, or took more memory than a page has.
    #[error("the plugin broke off")]
    BrokeOff,
    /// Too many of its pages broke a rule.
    #[error("the plugin draws pages that are none")]
    WrongPages,
    /// Something is wrong with Parties and not with the plugin.
    #[error("a fault of the program itself ended the page")]
    OurFault,
}

/// Why the code of a page cannot be made ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum CodeFault {
    /// It asks for what no page is given, or is too large.
    #[error("it is refused")]
    Refused,
    /// It is no code, or the compiler cannot take it.
    #[error("it cannot be compiled")]
    Unreadable,
    /// It takes too long. The user may try again.
    #[error("it takes too long to compile")]
    TooSlow,
    /// Another plugin takes too long. The user may try again.
    #[error("another plugin takes too long to compile")]
    Busy,
    /// The other pages take all the room there is.
    #[error("the pages that are open take all the room there is")]
    NoRoom,
}

/// A member the page shows or names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageMember {
    /// The member's user id.
    pub user_id: u64,
    /// The name the party shows. Of somebody who left, the last one known.
    pub name: String,
    /// Their picture, if they have one: [`SessionHandle::picture_of`] gives it.
    pub picture: Option<PictureHash>,
}

/// A sound to be heard now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageSound {
    /// Its path below `assets/` in the package.
    pub name: String,
    /// The file, a WAV.
    pub file: Bytes,
}

/// What is new of a page since [`PluginPage::next`] was last asked.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct PluginPageNews {
    /// How it stands, if that is another.
    pub state: Option<PluginPageState>,
    /// What differs from the page that was given out before, however many
    /// there were between the two.
    pub page: Option<Difference>,
    /// The pictures the plugin gave under these names came, changed or went
    /// ([`PluginPage::picture`]).
    pub pictures: Vec<String>,
    /// The members of the page or something about them is another
    /// ([`PluginPage::members`]).
    pub members: bool,
    /// To be heard now.
    pub sounds: Vec<PageSound>,
}

/// What became of what a person did.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub enum Acted {
    /// The page hears of it.
    Told,
    /// They want this opened. It is Parties that asks and opens; the plugin
    /// does not hear of it.
    Open(Link),
    /// Nobody hears of it: the page is not live, too much waits for it, or
    /// nobody can have done this.
    Refused,
}

/// A page that runs. Dropping it closes it.
pub struct PluginPage {
    activity_id: u64,
    board: Arc<Board>,
    /// What was given out last.
    shown: Arc<drawing::Page>,
}

impl fmt::Debug for PluginPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginPage")
            .field("activity_id", &self.activity_id)
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

impl SessionHandle {
    /// Opens the page of an activity and runs it. It answers at once: how the
    /// page stands, and why it ended, is at the page.
    ///
    /// The activity need not be in the state of the session yet.
    ///
    /// # Errors
    ///
    /// [`RunPageError`]: there is no page.
    pub fn run_page(&self, wanted: RunPage) -> Result<PluginPage, RunPageError> {
        check(&wanted.context)?;
        #[cfg(feature = "run-plugins")]
        return run::begin(self, wanted);
        #[cfg(not(feature = "run-plugins"))]
        Err(RunPageError::NotOnThisDevice)
    }
}

/// The rule for a language is that of the stream.
fn check(context: &PageContext) -> Result<(), RunPageError> {
    let open = OpenPage {
        activity_id: 0,
        language: context.language.clone(),
    };
    check_open(&open).map_err(|_| RunPageError::Language)
}

impl PluginPage {
    /// The activity it is of.
    #[must_use]
    pub const fn activity_id(&self) -> u64 {
        self.activity_id
    }

    /// How it stands right now.
    #[must_use]
    pub fn state(&self) -> PluginPageState {
        self.board.state()
    }

    /// The page as it is after what [`next`](Self::next) gave.
    #[must_use]
    pub fn page(&self) -> &drawing::Page {
        &self.shown
    }

    /// The file of a picture the page shows. `None` while it is not there, and
    /// for one there is not. Those of the package are there with the page.
    #[must_use]
    pub fn picture(&self, picture: &Picture) -> Option<Bytes> {
        self.board.picture(picture)
    }

    /// The members the page names, by their ids. Somebody nobody knows is not
    /// among them.
    #[must_use]
    pub fn members(&self) -> Arc<[PageMember]> {
        self.board.members()
    }

    /// Waits for something new. Whoever comes late gets everything since then
    /// at once, and of the pages the newest. `None` once it was said that the
    /// page is over. Cancel-safe.
    pub async fn next(&mut self) -> Option<PluginPageNews> {
        loop {
            let (mut news, newest) = self.board.news().await?;
            if let Some(newest) = newest {
                let difference = Difference::between(&self.shown, &newest);
                self.shown = newest;
                news.page = (!difference.is_empty()).then_some(difference);
            }
            // A page may draw the same once more.
            if news != PluginPageNews::default() {
                return Some(news);
            }
        }
    }

    /// A person did this on the page as it was given out last.
    pub fn act(&self, action: Action) -> Acted {
        if let Some(link) = self.link(&action) {
            return Acted::Open(link.clone());
        }
        if self.board.act(action) {
            Acted::Told
        } else {
            Acted::Refused
        }
    }

    fn link(&self, action: &Action) -> Option<&Link> {
        let Action::Pressed(key) = action else {
            return None;
        };
        let node = self.shown.nodes().iter().find(|node| node.key == *key)?;
        match &node.element {
            Element::Link(link) => Some(link),
            _ => None,
        }
    }

    /// The place, the language or the look of the client is another. The plugin
    /// on the server hears of another language when the page opens again.
    ///
    /// # Errors
    ///
    /// [`RunPageError::Language`], and nothing changed.
    pub fn set_context(&self, context: PageContext) -> Result<(), RunPageError> {
        check(&context)?;
        self.board.set_context(context);
        Ok(())
    }

    /// Closes the page and waits until nothing of it is left.
    pub async fn stop(self) {
        self.board.stop();
        self.board.over().await;
    }
}

impl Drop for PluginPage {
    fn drop(&mut self) {
        self.board.stop();
    }
}

#[cfg(not(feature = "run-plugins"))]
pub(crate) struct PluginPages;

#[cfg(not(feature = "run-plugins"))]
impl PluginPages {
    pub fn new(_notes: Option<std::path::PathBuf>) -> Self {
        Self
    }

    pub const fn end(&self) {}

    pub fn close(&self, _runtime: &tokio::runtime::Handle) -> core::future::Ready<()> {
        core::future::ready(())
    }
}
