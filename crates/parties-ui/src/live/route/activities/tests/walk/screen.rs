//! What the user of a walk gave the whole screen, and that the way back and forward again
//! leads to where they were.

use super::canvas::Presses;
use super::*;
use crate::live::route::{full_screen, stream_wishes};
use crate::model::{ActivityPage, Direction, WholeScreen};

/// What has the whole screen, by what the user knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fills {
    Page(u64),
    Stream(u64),
}

impl Walk {
    /// Whether `command` gives the whole screen to the page: it is the page in the middle
    /// of the channel they look at, and not over.
    pub(super) fn page_fills(&mut self, command: &Command) -> bool {
        let Command::SetFullscreen(Some(WholeScreen::Page(number))) = command else {
            return false;
        };
        let has_it = |page: &ActivityPage| {
            page.number == *number && page.on_canvas && !matches!(page.stands, PageStands::Over(_))
        };
        self.window
            .page()
            .is_some_and(|page| has_it(&page) && self.looks_at(&page))
    }

    /// Whether the channel of the page is what the middle of the window is about.
    fn looks_at(&self, page: &ActivityPage) -> bool {
        let view = &self.window.view;
        view.view == View::Party(page.activity.party)
            && view.party_settings.is_none()
            && view.center == CenterView::Room
    }

    /// Who pressed `command` wants this on the whole screen from now on. What they press
    /// for the one of the two takes it from the other.
    pub(super) fn asked_for_the_screen(&mut self, command: &Command, page_fills: bool) {
        let is_now = |at: u32| at == self.person.presses.now();
        let Presses { page, stream, .. } = self.person.presses;
        let has_stream = self.window.view.watched.full_screen().is_some();
        self.person.fills = match command {
            Command::SetFullscreen(None) | Command::GoBack | Command::GoForward => None,
            Command::SetFullscreen(Some(WholeScreen::Page(number))) if page_fills => {
                self.person.presses.page = self.person.presses.now();
                self.person.wants = None;
                self.person.started = None;
                Some(Fills::Page(number.0))
            }
            Command::SetFullscreen(Some(WholeScreen::Stream((owner, _)))) if is_now(stream) => {
                Some(Fills::Stream(owner.0))
            }
            _ if is_now(stream) && !has_stream => None,
            _ if is_now(page) || is_now(self.person.wanted_at) => None,
            _ => self.person.fills,
        };
    }

    /// The whole screen is where they want it: with the page, for as long as it is in
    /// the middle of what they look at and runs, and with nothing that they did not give
    /// it to.
    pub(super) fn is_on_the_screen(&mut self) {
        let view = &self.window.view;
        let page = self.window.page();
        let fills = view.page_fills_screen();
        assert!(
            !fills || view.watched.full_screen().is_none(),
            "two have it"
        );
        let Some(Fills::Page(number)) = self.person.fills else {
            return assert!(!fills, "nobody gave it the whole screen");
        };
        let has_it = page.filter(|page| {
            let is_over = matches!(page.stands, PageStands::Over(_));
            page.number.0 == number && page.on_canvas && !is_over && self.looks_at(page)
        });
        assert_eq!(fills, has_it.is_some(), "the page {number}");
        let Some(page) = has_it else {
            self.person.fills = None;
            return;
        };
        assert!(page.full_screen && full_screen(view, &self.window.sources));
        assert!(
            self.window.wish().is_some_and(|wish| wish.seen),
            "a black screen"
        );
        let apart = |track: u32| {
            let owner = SHARERS[0] - 1 + u64::from(track);
            view.watched
                .iter()
                .any(|it| it.owner == owner && it.popped_out)
        };
        let wishes = stream_wishes(view, &self.window.sources);
        let under = wishes.iter().filter(|wish| !apart(wish.stream.track));
        assert!(under.clone().all(|wish| !wish.pictures), "under the page");
        self.seen.on_screen += 1;
    }

    /// There and back again: the streams of the canvas, the page and what was started are
    /// as they were. Not while they are on the way to another channel, whose streams are
    /// not there yet. Of the places only the channel says which streams there are: behind a
    /// chat those of the last one run on.
    pub(super) fn goes_round(&mut self, first: Direction) {
        let (there, back) = match first {
            Direction::Back => (Command::GoBack, Command::GoForward),
            Direction::Forward => (Command::GoForward, Command::GoBack),
        };
        // The whole screen is no place to come back to.
        self.does(Command::SetFullscreen(None));
        self.window.notes_the_place();
        let (place, canvas) = (self.place(), self.canvas());
        let starts = self.person.started.clone();
        self.does(there);
        self.window.notes_the_place();
        self.holds();
        let has_gone = place != self.place() || canvas != self.canvas();
        if !has_gone || self.is_on_the_way() {
            return;
        }
        self.does(back);
        assert!(place == self.place(), "another place");
        let now = self.canvas();
        assert_eq!(now.page, canvas.page, "after the way there and back");
        if place.is_room() {
            assert_eq!(now.streams, canvas.streams, "after the way there and back");
        }
        assert_eq!(self.person.started, starts);
        self.seen.round_trips += 1;
    }
}
