//! What a press of the person takes back of what they pressed before, as far as
//! that leads to the page of an activity. All of it is said here and nowhere
//! else, so that the press that came last counts in whatever order they come.
//!
//! | Press | The way to a page | The question about one | A start that is not answered |
//! |---|---|---|---|
//! | For a page: its line, "Try again", "Open" in the question, to give it the whole screen | goes, this one is in its place | stays | opens its line only |
//! | The channel the user is in | goes | stays | stays |
//! | Another channel, or to leave | goes | goes | opens its line only |
//! | A stream: to watch or add it, to bring it back from its own window, to give it the whole screen | stays, and comes behind the stream | stays | opens its line only |
//! | A start | stays | stays | the earlier one opens its line only, and so does this one beside a way or a question |
//! | Against a page: "Close", into its line, "End for everybody" | goes if it is that page | goes if it is that page | stays |
//! | "Cancel" in the question | stays | goes | was taken back by what asked |
//!
//! A page opens at once, so after "Try again" nothing is on its way but the page
//! itself or the question of another maker. What is on show is a matter of no
//! press: who turned to a text channel, to Home, to another party or to a question
//! has nothing opened under that (`route::activity_page`).
//!
//! # A page and streams on the canvas
//!
//! They lie beside each other, and a press for one of them leaves the other alone:
//!
//! | Press | The page | The streams of the canvas |
//! |---|---|---|
//! | For a page, and a start that opens one | opens, or comes back onto the canvas | stay |
//! | "Watch" | stays | only this one |
//! | "Add" | stays | this one too |
//! | "Stop watching", and the way back in the bar of a stream | stays | without this one |
//! | "Close", "End for everybody" | goes | stay |
//! | Escape, the channel on show pressed in its block | goes into its line | none |
//! | Back and Forward: a press for neither | stays; from the whole screen it comes back into the window, and nothing else happens | those of the place |
//! | The whole screen for one of them | stays | stay |
//!
//! One of them has the whole screen at most, and who asks last has it. A press for the
//! page or for a stream that asks for no whole screen takes it from the other kind,
//! or it would open what it asks for where nobody sees it; "Watch" under a stream on
//! the whole screen hands it on to the stream that comes. Nor does a page that
//! opens, or comes back onto the canvas, have it
//! ([`ViewState::fill_screen_with_page`]).
//!
//! Where there is no room for both, what was pressed last of a page and a stream is
//! drawn ([`ViewState::on_canvas`]). The other is open still: the sound of a stream
//! goes on, a page runs on, and it is drawn again once there is room. A change of
//! size, Back and Forward are no such press and change nothing of which was last. A
//! page of which nothing runs any more goes with its room.
//!
//! # Where the person is
//!
//! The party says late where it has them, so a press counts by where they are
//! going: after "Leave" they are in no channel, and on the way to another that one is
//! theirs ([`RoomPresses`](super::RoomPresses)).
//!
//! # A dialog
//!
//! Nothing opens under one, whichever it is ([`ViewState::has_dialog`]).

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
                self.leave_screen();
            }
            Press::OwnRoom => pages.ahead = None,
            Press::OtherRoom => {
                pages.ahead = None;
                pages.starts = None;
                self.asks_no_more(|_| true);
            }
            Press::Stream => {
                pages.starts = None;
                pages.stream_opened();
            }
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

    /// Whether a dialog is open, of all that lie over the window: the ones of
    /// [`ShellState::dialog`](crate::model::ShellState::dialog).
    pub fn has_dialog(&self) -> bool {
        let features = self.updates.as_ref().map(|updates| &updates.features);
        self.join.is_some()
            || self.trust.is_some()
            || self.key_dialog.is_some()
            || self.crop.is_some()
            || self.share.is_some()
            || self.camera.is_some()
            || self.music.is_some()
            || self.prompt.is_some()
            || features.is_some_and(Option::is_some)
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
