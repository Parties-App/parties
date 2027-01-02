//! The page of an activity, as the frame around it in the middle of the window
//! shows it.
//!
//! What its plugin draws is not in here: it goes past the state of the window
//! to the board that draws it ([`PageBoard`](crate::components::PageBoard)).

use super::ActivityRef;
use crate::model::{Picture, RoomId, View};

/// Which page it is, of all the window opened. What is done to a page is done to
/// this one: another that stands in its place by then hears nothing of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PageNumber(pub u64);

/// The page of an activity the user has open. There is one at a time.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityPage {
    pub number: PageNumber,
    pub activity: ActivityRef,
    /// The voice channel the activity runs in.
    pub room: RoomId,
    /// What the activity is called.
    pub name: String,
    /// The picture of its plugin, once it is here.
    pub picture: Option<Picture>,
    /// The name of the member who started it.
    pub started_by: String,
    /// The user may end it for everybody.
    pub can_end: bool,
    /// It has the middle of the room. Otherwise it was put away: it goes on, and
    /// its line in the list of channels leads back to it.
    pub on_canvas: bool,
    /// The user opened it after the streams on the canvas: where there is no room
    /// for both, it is the page that is drawn.
    pub opened_last: bool,
    /// It has the whole screen: the window draws nothing else, and the shell has made
    /// it as large as its monitor.
    pub full_screen: bool,
    pub stands: PageStands,
}

/// How a page stands.
#[derive(Clone, Debug, PartialEq)]
pub enum PageStands {
    /// It was opened a moment ago, and nothing is said yet.
    Opening,
    /// What it needs is fetched and made ready.
    GettingReady {
        /// How much of it is done, in percent.
        done: u8,
        /// Another page is made ready first.
        waits: bool,
    },
    /// It was open, and the party starts its plugin again. Nobody knows how long
    /// that takes, and nothing that was made ready is made ready once more.
    StartingAgain,
    /// What the plugin draws is on it.
    Open,
    /// The same, and nobody hears of what is done on it: the connection to the
    /// party is lost, or the page broke off. It lasts until the page is live again.
    Lost,
    /// Nothing of it runs any more.
    Over(PageNotice),
}

/// What stands in the place of a page that is over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageNotice {
    pub title: String,
    /// The sentences under the title; empty for none.
    pub text: String,
    pub offers: PageOffer,
}

/// What a page that is over offers to press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageOffer {
    /// Nothing but to close it in its bar.
    Nothing,
    Close,
    TryAgain,
    OpenAgain,
    /// The newer version of it.
    OpenIt,
    /// Parties ended while it had the page: to leave it, or to open it all the
    /// same.
    OpenAnyway,
}

impl PageOffer {
    /// Whether the page can be opened anew from here.
    pub const fn opens(self) -> bool {
        matches!(
            self,
            Self::TryAgain | Self::OpenAgain | Self::OpenIt | Self::OpenAnyway
        )
    }
}

impl ActivityPage {
    /// Whether it has the middle of `room` while the window shows `view`. Two
    /// parties may have rooms with the same number.
    pub fn fills(&self, view: View, room: RoomId) -> bool {
        self.on_canvas && view == View::Party(self.activity.party) && self.room == room
    }

    /// Whether what the plugin drew is on show.
    pub const fn is_drawn(&self) -> bool {
        matches!(self.stands, PageStands::Open | PageStands::Lost)
    }
}
