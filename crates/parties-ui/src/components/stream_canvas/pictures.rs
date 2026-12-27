//! The places of the pictures on the canvas ([`Pictures`]), and what becomes
//! of the pointer and the keyboard that are on one when others come or go.

use std::sync::{
    Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use lurq::core::{ElementRef, Signal};

use crate::{
    components::stream_view::{End, Enters},
    model::StreamName,
    view_model::{
        ShellModel,
        watched::{Stood, in_its_place},
    },
};

/// The pictures of one canvas.
///
/// What comes under a resting pointer on the canvas, or moves there, waits for
/// a move whatever brought it, a press of that pointer too: no guard
/// holds the slider in the bar of a stream.
///
/// When a picture goes, by a press or by itself, the keyboard that was on it
/// or in its bar goes to the one that has its place in the order now, else to
/// the last one. A stream alone is no stop: there it goes into the bar.
/// The button that brings streams back from windows of their own stands for
/// the pictures while there are none.
pub(super) struct Pictures {
    /// Those that were drawn last, in their order.
    drawn: Mutex<Vec<Picture>>,
    stood: Stood,
    /// A stream had the whole screen when the canvas was drawn last.
    full_screen: AtomicBool,
    /// The picture the keyboard is on, or was last: Tab comes to that one.
    pub(super) kept: Signal<Option<StreamName>>,
    /// The canvas was drawn once.
    drawn_once: AtomicBool,
}

/// What the canvas knows of one picture for as long as its cell lives.
#[derive(Clone)]
pub(super) struct Picture {
    stream: StreamName,
    pub(super) place: ElementRef,
    /// The stop of the keyboard on it, which there is beside others.
    pub(super) stop: ElementRef,
    pub(super) enters: Enters,
    /// It came after the canvas was first drawn.
    pub(super) came: bool,
}

impl Picture {
    fn new(stream: StreamName, came: bool) -> Self {
        Self {
            stream,
            place: ElementRef::new(),
            stop: ElementRef::new(),
            enters: Signal::new(None),
            came,
        }
    }

    /// Whether the keyboard is on the picture or in its bar, where `before`
    /// are the pictures that were drawn.
    fn has_the_keyboard(&self, before: &[Self]) -> bool {
        has_the_keyboard(&self.place) || before.len() > 1 && has_the_keyboard(&self.stop)
    }
}

/// Where the pictures are.
fn places(pictures: &[Picture]) -> impl Iterator<Item = (StreamName, &ElementRef)> {
    pictures
        .iter()
        .map(|picture| (picture.stream, &picture.place))
}

/// Where the keyboard goes from what is not there any more.
enum Next {
    /// To a picture.
    Picture(ElementRef),
    /// Into the bar of a picture.
    Bar(Enters),
    /// To the button on the canvas.
    BringBack,
}

fn has_the_keyboard(place: &ElementRef) -> bool {
    place.focus_visible_within_signal().get_untracked()
}

/// Where the keyboard goes from the pictures in `before`, or from the button
/// on `canvas` where there were none, when those in `now` take their place.
/// `None` where it stays, was elsewhere, or goes to the tile of `followed`.
fn leads_to(
    before: &[Picture],
    now: &[Picture],
    (canvas, followed): (&ElementRef, Option<StreamName>),
) -> Option<Next> {
    let names =
        |all: &[Picture]| -> Vec<StreamName> { all.iter().map(|picture| picture.stream).collect() };
    let (streams, others) = (names(before), names(now));
    let had_it = |picture: &Picture| picture.has_the_keyboard(before);
    let next = match before.iter().position(had_it) {
        Some(on) if others.contains(&streams[on]) => {
            // A picture that is alone now is no stop any more.
            if now.len() > 1 || has_the_keyboard(&before[on].place) {
                return None;
            }
            Some(streams[on])
        }
        Some(on) if followed == Some(streams[on]) => return None,
        Some(on) => in_its_place(&streams, on, &others),
        None if before.is_empty() && has_the_keyboard(canvas) => Some(*others.first()?),
        None => return None,
    };
    let picture = next.and_then(|next| now.iter().find(|picture| picture.stream == next));
    Some(match picture {
        Some(picture) if now.len() > 1 => Next::Picture(picture.stop.clone()),
        Some(picture) => Next::Bar(picture.enters.clone()),
        None => Next::BringBack,
    })
}

impl Pictures {
    pub(super) fn new() -> Self {
        Self {
            drawn: Mutex::default(),
            stood: Stood::default(),
            full_screen: AtomicBool::new(false),
            kept: Signal::new(None),
            drawn_once: AtomicBool::new(false),
        }
    }

    fn drawn(&self) -> MutexGuard<'_, Vec<Picture>> {
        self.drawn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The pictures of `streams` are about to be drawn. Returns where the
    /// keyboard goes that was on what is not there any more, once it is
    /// drawn: a bar brings it in itself.
    pub(super) fn draws(&self, model: &ShellModel, streams: &[StreamName]) -> Option<ElementRef> {
        let mut drawn = self.drawn();
        self.stood.before(model.under_pointer(places(&drawn)));
        let full_screen = model.full_screen().is_some();
        if self.full_screen.swap(full_screen, Ordering::Relaxed) != full_screen {
            // The whole screen takes the clock away that would close it.
            model.close_opened(|_| true);
            if !full_screen {
                // The strip and the room are back too, wherever the pointer is.
                model.wait_for_a_move();
            }
        }
        let came = self.drawn_once.swap(true, Ordering::Relaxed);
        let known = |stream: StreamName| drawn.iter().find(|picture| picture.stream == stream);
        let now: Vec<_> = streams
            .iter()
            .map(|stream| {
                known(*stream)
                    .cloned()
                    .unwrap_or_else(|| Picture::new(*stream, came))
            })
            .collect();
        let followed = model.followed_by_the_keyboard();
        let next = leads_to(&drawn, &now, (&model.canvas_area(), followed));
        *drawn = now;
        match next? {
            Next::Picture(stop) => Some(stop),
            Next::Bar(enters) => {
                // The bar may be away, or go with the pointer that keeps it.
                enters.set(Some(End::First));
                None
            }
            Next::BringBack => Some(model.canvas_area()),
        }
    }

    /// The picture of `stream`, one of those that are drawn.
    pub(super) fn of(&self, stream: StreamName) -> Option<Picture> {
        let drawn = self.drawn();
        drawn
            .iter()
            .find(|picture| picture.stream == stream)
            .cloned()
    }

    /// The pictures are laid out as they were drawn last.
    pub(super) fn laid_out(&self, model: &ShellModel) {
        let drawn = self.drawn();
        let under = || model.under_pointer(places(&drawn));
        if self.stood.changed(under) {
            model.wait_for_a_move();
            let brought = under().filter(|_| model.just_pointed(true));
            if let Some((stream, _)) = brought {
                model.pointer_goes_to(stream);
            }
        }
    }
}
