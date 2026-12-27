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
/// goes to the one that has its place in the order now, else to the last one.
/// The button that brings streams back from windows of their own stands for
/// the pictures while there are none.
#[derive(Default)]
pub(super) struct Pictures {
    /// Those that were drawn last, in their order.
    drawn: Mutex<Vec<Picture>>,
    stood: Stood,
    /// A stream had the whole screen when the canvas was drawn last.
    full_screen: AtomicBool,
}

/// What the canvas knows of one picture for as long as its cell lives.
#[derive(Clone)]
pub(super) struct Picture {
    stream: StreamName,
    pub(super) place: ElementRef,
    pub(super) enters: Enters,
}

impl Picture {
    fn new(stream: StreamName) -> Self {
        Self {
            stream,
            place: ElementRef::new(),
            enters: Signal::new(None),
        }
    }
}

/// Where the pictures are.
fn places(pictures: &[Picture]) -> impl Iterator<Item = (StreamName, &ElementRef)> {
    pictures
        .iter()
        .map(|picture| (picture.stream, &picture.place))
}

/// Where the keyboard goes from what is not there any more.
enum Next<'a> {
    /// Into the bar of a picture.
    Bar(&'a Picture),
    /// To the button on the canvas.
    BringBack,
}

fn has_the_keyboard(place: &ElementRef) -> bool {
    place.focus_visible_within_signal().get_untracked()
}

/// Where the keyboard goes from the pictures in `before`, or from the button
/// on `canvas` where there were none, when those in `now` take their place.
/// `None` where it stays, was elsewhere, or goes to the tile of `followed`.
fn leads_to<'a>(
    before: &[Picture],
    now: &'a [Picture],
    (canvas, followed): (&ElementRef, Option<StreamName>),
) -> Option<Next<'a>> {
    let names =
        |all: &[Picture]| -> Vec<StreamName> { all.iter().map(|picture| picture.stream).collect() };
    let (streams, others) = (names(before), names(now));
    let had_it = |picture: &Picture| has_the_keyboard(&picture.place);
    let next = match before.iter().position(had_it) {
        Some(on) if others.contains(&streams[on]) || followed == Some(streams[on]) => return None,
        Some(on) => in_its_place(&streams, on, &others),
        None if before.is_empty() && has_the_keyboard(canvas) => Some(*others.first()?),
        None => return None,
    };
    let picture = next.and_then(|next| now.iter().find(|picture| picture.stream == next));
    Some(picture.map_or(Next::BringBack, Next::Bar))
}

impl Pictures {
    fn drawn(&self) -> MutexGuard<'_, Vec<Picture>> {
        self.drawn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The pictures of `streams` are about to be drawn. The keyboard that was
    /// on what is not there any more is led into the bar of the next picture;
    /// returns whether it goes to the button on the canvas instead.
    pub(super) fn draws(&self, model: &ShellModel, streams: &[StreamName]) -> bool {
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
        let known = |stream: StreamName| drawn.iter().find(|picture| picture.stream == stream);
        let now: Vec<_> = streams
            .iter()
            .map(|stream| {
                known(*stream)
                    .cloned()
                    .unwrap_or_else(|| Picture::new(*stream))
            })
            .collect();
        let followed = model.followed_by_the_keyboard();
        let next = leads_to(&drawn, &now, (&model.canvas_area(), followed));
        if let Some(Next::Bar(picture)) = next {
            // The bar may be away, or go with the pointer that keeps it.
            picture.enters.set(Some(End::First));
        }
        let brings_back = matches!(next, Some(Next::BringBack));
        *drawn = now;
        brings_back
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
