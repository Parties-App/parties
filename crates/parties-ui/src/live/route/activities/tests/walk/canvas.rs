//! What the user of a walk did to the canvas: which of a page and the streams they
//! pressed last, and what each press has to leave alone.

use super::*;
use crate::live::route::stream_wishes;

/// What is on the canvas before a press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Canvas {
    pub(super) streams: Vec<u64>,
    pub(super) page: Option<u64>,
}

/// When they pressed what, by the number of the press.
#[derive(Debug, Default)]
pub(super) struct Presses {
    now: u32,
    /// For the page that is on the canvas.
    page: u32,
    /// For a stream, or for the whole screen of one.
    stream: u32,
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

impl Walk {
    pub(super) fn canvas(&self) -> Canvas {
        let view = &self.window.view;
        let page = view.activities.pages.open().filter(|page| page.in_front);
        Canvas {
            streams: view.watched.on_canvas().map(|it| it.owner).collect(),
            page: page.map(|page| page.number().0),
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
            Command::SetStreamFullscreen(fills) => {
                assert!(is_as_before);
                if let Some((owner, _)) = fills
                    && self.window.view.watched.full_screen().is_some()
                {
                    self.pressed_a_stream(owner.0, &now);
                }
            }
            Command::CloseStream => return assert!(now.streams.is_empty() && now.page.is_none()),
            // The way to a page leads out of the channel of the streams.
            Command::Activities(_) | Command::AcceptPrompt | Command::CancelPrompt => {
                let goes = self.window.view.room_presses.ahead().is_some();
                return assert!(is_as_before || goes && now.streams.is_empty());
            }
            _ => return,
        }
        assert_eq!(now.page, before.page, "the page beside it");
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
        let has_both = canvas.page.is_some() && !canvas.streams.is_empty();
        assert!(!fills || !has_both || stream > page, "over the page");
        let wishes = stream_wishes(view, &self.window.sources);
        let pictures = wishes.iter().filter(|wish| wish.pictures).count();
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
