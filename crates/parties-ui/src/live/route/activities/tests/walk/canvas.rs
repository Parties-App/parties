//! What the user of a walk did to the canvas: which of a page and the streams they
//! pressed last, and what each press has to leave alone.

use super::*;
use crate::live::route::stream_wishes;
use crate::model::WholeScreen;

/// What is on the canvas before a press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Canvas {
    pub(super) streams: Vec<u64>,
    /// The streams in windows of their own.
    apart: Vec<u64>,
    pub(super) page: Option<u64>,
    /// Nothing of that page runs any more.
    is_over: bool,
}

/// When they pressed what, by the number of the press.
#[derive(Debug, Default)]
pub(super) struct Presses {
    now: u32,
    /// For the page that is on the canvas.
    pub(super) page: u32,
    /// For a stream, or for the whole screen of one.
    pub(super) stream: u32,
}

impl Presses {
    pub(super) const fn next(&mut self) {
        self.now += 1;
    }

    pub(super) const fn now(&self) -> u32 {
        self.now
    }

    /// The page on the canvas is there by the press with this number.
    pub(super) const fn page_came(&mut self, press: u32) {
        self.page = press;
    }
}

impl Canvas {
    /// All that are watched, wherever.
    fn all(&self) -> BTreeSet<u64> {
        self.streams.iter().chain(&self.apart).copied().collect()
    }
}

impl Walk {
    pub(super) fn canvas(&self) -> Canvas {
        let view = &self.window.view;
        let page = view.activities.pages.open().filter(|page| page.in_front);
        let apart = view.watched.iter().filter(|it| it.popped_out);
        Canvas {
            apart: apart.map(|it| it.owner).collect(),
            streams: view.watched.on_canvas().map(|it| it.owner).collect(),
            page: page.map(|page| page.number().0),
            is_over: page.is_some_and(|page| page.is_over()),
        }
    }

    /// The user pressed `command` on the canvas of `before`.
    pub(super) fn leaves_alone(&mut self, command: &Command, before: &Canvas) {
        let now = self.canvas();
        let is_as_before = now.streams == before.streams;
        match command {
            Command::WatchStream(owner, _) => {
                assert!(is_as_before || now.streams == [owner.0]);
                self.pressed_a_stream(owner.0, &now);
            }
            Command::AddStream((owner, _)) => {
                let added = [&before.streams[..], &[owner.0]].concat();
                assert!(is_as_before || now.streams == added);
                self.pressed_a_stream(owner.0, &now);
            }
            Command::LeaveStream((owner, _)) => {
                let mut rest = before.streams.clone();
                rest.retain(|stream| *stream != owner.0);
                assert_eq!(now.streams, rest);
            }
            Command::SetFullscreen(fills) => {
                assert!(is_as_before);
                if let Some(WholeScreen::Stream((owner, _))) = fills
                    && self.window.view.watched.full_screen().is_some()
                {
                    self.pressed_a_stream(owner.0, &now);
                }
            }
            // They press no stream by it, and the page is no part of a place. Which
            // streams come is told by the way there and back ([`Self::goes_round`]).
            Command::GoBack | Command::GoForward => {}
            Command::PopOutStream((owner, _)) => {
                let mut rest = before.streams.clone();
                rest.retain(|stream| stream != &owner.0);
                assert_eq!(now.streams, rest);
                assert_eq!(now.all(), before.all());
            }
            Command::ReturnStream((owner, _)) => {
                assert_eq!(now.all(), before.all());
                if before.apart.contains(&owner.0) {
                    self.pressed_a_stream(owner.0, &now);
                }
            }
            Command::ReturnStreams => {
                assert_eq!((now.all(), now.apart.len()), (before.all(), 0));
                if let Some(owner) = before.apart.first() {
                    self.pressed_a_stream(*owner, &now);
                }
            }
            // What is of the channel the party has them in goes with no press for it.
            Command::JoinRoom(_) => return assert!(is_as_before || self.goes_elsewhere()),
            Command::CloseStream => return assert!(now.streams.is_empty() && now.page.is_none()),
            // The way to a page leads out of the channel of the streams.
            Command::Activities(_) | Command::AcceptPrompt | Command::CancelPrompt => {
                let goes = self.goes_elsewhere();
                return assert!(is_as_before || goes && now.streams.is_empty());
            }
            _ => return,
        }
        // What is over goes with the room it had.
        let goes = now.page.is_none() && before.is_over && !self.has_page_room();
        assert!(now.page == before.page || goes, "the page beside it");
    }

    /// Whether they are on the way to another channel than the party has them in.
    fn goes_elsewhere(&self) -> bool {
        let ahead = self.window.view.room_presses.ahead();
        let mut sessions = self.window.sources.sessions.iter();
        ahead.is_some_and(|ahead| {
            let session = sessions.find(|one| one.key == ahead.session);
            session.and_then(|one| one.data.own_room()) != Some(ahead.room)
        })
    }

    /// Whether what ends on the page is read there: it has the room, or a part of it.
    pub(super) fn has_page_room(&self) -> bool {
        let Presses { page, stream, .. } = self.person.presses;
        let is_alone = self.canvas().streams.is_empty();
        is_alone || self.window.view.canvas_holds_both || page > stream
    }

    fn pressed_a_stream(&mut self, stream: u64, now: &Canvas) {
        if now.streams.contains(&stream) {
            self.person.presses.stream = self.person.presses.now;
            self.person.started = None;
        }
    }

    /// What is drawn of the canvas is what they pressed last, where there is room for
    /// one, and all of it where there is for both.
    pub(super) fn is_drawn(&self) {
        let canvas = self.canvas();
        let view = &self.window.view;
        let Presses { page, stream, .. } = self.person.presses;
        let fills = view.watched.full_screen().is_some();
        if view.page_fills_screen() {
            // The whole of it is told apart ([`Self::is_on_the_screen`]).
            return;
        }
        let has_both = canvas.page.is_some() && !canvas.streams.is_empty();
        assert!(!fills || !has_both || stream > page, "over the page");
        let wishes = stream_wishes(view, &self.window.sources);
        // One in a window of its own is seen wherever this one is.
        let is_here = |track: u32| {
            canvas
                .streams
                .contains(&(SHARERS[0] - 1 + u64::from(track)))
        };
        let wishes = wishes.iter().filter(|wish| is_here(wish.stream.track));
        let pictures = wishes.filter(|wish| wish.pictures).count();
        let seen = self.window.wish().is_some_and(|wish| wish.seen);
        if !has_both || fills {
            return;
        }
        assert!(view.canvas_holds_both || !(seen && pictures > 0), "both");
        // Until they are back where they pressed it, the page waits for them.
        let comes = self.person.wants.is_some() && self.is_on_the_way();
        if !view.canvas_holds_both && !comes {
            assert!(!seen || page > stream, "the stream came last");
            assert!(pictures == 0 || stream > page, "the page came last");
        }
    }
}
