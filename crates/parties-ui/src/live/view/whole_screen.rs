//! What has the whole screen: a stream of the canvas, or the page of an activity.
//!
//! One thing at a time has it, and who asks last has it. Each of the two keeps for
//! itself whether it was given the screen, so that this goes with it whatever ends it.
//! That they never both have it is seen to here: nothing else gives it to either.

use super::{Press, StreamOf, ViewState};
use crate::model::{CenterView, PageNumber, PartyId, View};

impl ViewState {
    /// The whole screen for this stream, if it is on the canvas. Any other changes
    /// nothing: what has the screen keeps it.
    pub fn fill_screen_with_stream(&mut self, stream: StreamOf) {
        self.watched.fill_screen(stream);
        if self.watched.full_screen() == Some(stream) {
            self.pressed(Press::Stream);
            self.close_menus();
        }
    }

    /// The same for the page with this number, unless it is over.
    pub fn fill_screen_with_page(&mut self, number: PageNumber) {
        let page = self.activities.pages.open();
        let can_fill =
            page.is_some_and(|page| page.number() == number && page.in_front && !page.is_over());
        if can_fill {
            self.pressed(Press::ForPage);
            self.activities.pages.fill_screen(number);
            self.close_menus();
        }
    }

    /// Nothing has it: the canvas is in the window.
    pub fn leave_screen(&mut self) {
        self.watched.leave_screen();
        self.activities.pages.leave_screen();
    }

    /// Whether the page of an activity has it.
    pub fn page_fills_screen(&self) -> bool {
        let page = self.activities.pages.open();
        page.is_some_and(super::OpenPage::fills_screen)
    }

    pub fn has_full_screen(&self) -> bool {
        self.watched.full_screen().is_some() || self.page_fills_screen()
    }

    /// Whether a picture of `stream` on the canvas is under what has it.
    pub fn is_under_the_screen(&self, stream: StreamOf) -> bool {
        let other = self
            .watched
            .full_screen()
            .is_some_and(|full| full != stream);
        other || self.page_fills_screen()
    }

    /// Whether the middle of the window is the voice room of this party. It says
    /// nothing of whether the user is in one there.
    pub fn looks_at_the_room_of(&self, party: u64) -> bool {
        self.onboarding.is_none()
            && self.view == View::Party(PartyId(party))
            && self.party_settings.is_none()
            && self.center == CenterView::Room
    }
}
