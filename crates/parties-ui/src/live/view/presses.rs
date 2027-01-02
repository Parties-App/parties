//! What a press of the person takes back of what they pressed before, as far as
//! that leads to the page of an activity. All of it is said here and nowhere
//! else, so that the press that came last counts in whatever order they come, but for
//! what is named at the end.
//!
//! | Press | The way to a page | The question about one | A start that is not answered |
//! |---|---|---|---|
//! | For a page: its line, "Try again", "Open" in the question | goes, this one is in its place | stays | opens its line only |
//! | The channel the user is in | goes | stays | stays |
//! | Another channel, or to leave | goes | goes | opens its line only |
//! | A stream: to watch it, or to bring it back from its own window | stays | stays | opens its line only |
//! | A start | stays | stays | the earlier one opens its line only, and so does this one beside a way or a question |
//! | Against a page: "Close", into its line, "End for everybody" | goes if it is that page | goes if it is that page | stays |
//! | "Cancel" in the question | stays | goes | was taken back by what asked |
//!
//! A page opens at once, so after "Try again" nothing is on its way but the page
//! itself or the question of another maker. What is on show is a matter of no
//! press: who turned to a text channel, to Home, to another party or to a question
//! has nothing opened under that (`route::activity_page`).
//!
//! What does not hold yet. Each of these needs a press while the party has not
//! answered the one before, or a start that did not begin:
//!
//! - The line of a page in the channel the user has just left, before the party
//!   answered that: it takes them for somebody who is there still and does not join
//!   again. The page opens and closes with the channel. In the same way a press on
//!   the channel the party named last counts as one on their own, also while they
//!   are on the way to another.
//! - A dialog that is no question (sharing, the camera menu, joining with a code and
//!   the others the window has beside `ViewState::prompt`) stops nothing: a page
//!   opens behind it.
//! - To give a stream the whole screen is no press here: what was started before
//!   opens its page and takes the screen from it.
//! - A stream leaves the way to a page alone, for that leads out of the channel of
//!   the stream. Where the way leads back into the channel the user is in, the page
//!   comes over the stream, though that was pressed last.

use super::{AskedPage, StartNumber, ViewState};
use crate::live::source::SessionKey;
use crate::model::{ActivityRef, Confirm, ConfirmAction, Prompt};

/// A press of the person, by what it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    ForPage,
    OwnRoom,
    /// Another voice channel, or none.
    OtherRoom,
    Stream,
    Start(StartNumber),
    /// The page of this activity is closed, put into its line, or ended.
    AgainstPage(SessionKey, ActivityRef),
}

impl ViewState {
    /// The person pressed this: what it takes back is not on its way any more.
    pub fn pressed(&mut self, press: Press) {
        let pages = &mut self.activities.pages;
        match press {
            Press::ForPage => {
                pages.ahead = None;
                pages.starts = None;
            }
            Press::OwnRoom => pages.ahead = None,
            Press::OtherRoom => {
                pages.ahead = None;
                pages.starts = None;
                self.asks_no_more(|_| true);
            }
            Press::Stream => pages.starts = None,
            Press::Start(number) => {
                let is_alone = pages.ahead.is_none() && pages.asked.is_none();
                pages.starts = is_alone.then_some(number);
            }
            Press::AgainstPage(session, activity) => {
                let is_it = (session, activity);
                pages
                    .ahead
                    .take_if(|ahead| (ahead.session, ahead.activity) == is_it);
                self.asks_no_more(|asked| (asked.session, asked.activity) == is_it);
            }
        }
    }

    /// Whether the dialog on show is the question about a page.
    pub fn asks_about_a_page(&self) -> bool {
        matches!(
            &self.prompt,
            Some(Prompt::Confirm(Confirm {
                action: ConfirmAction::OpenActivity(_),
                ..
            }))
        )
    }

    /// The question about a page goes, if it is about one of `these`.
    fn asks_no_more(&mut self, these: impl FnOnce(&AskedPage) -> bool) {
        let asked = &mut self.activities.pages.asked;
        if asked.take_if(|asked| these(asked)).is_some() && self.asks_about_a_page() {
            self.prompt = None;
        }
    }
}
