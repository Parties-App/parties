//! The places of the pictures on the canvas ([`Pictures`]), and what becomes
//! of the pointer and the keyboard that are on one when others come or go.

use std::sync::{
    Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use lurq::core::{ElementRef, Signal};

use crate::{
    components::stream_view::{BarControl, ControlPlaces, End, Enters},
    model::StreamName,
    view_model::{
        ShellModel,
        watched::{Opened, Stood, in_its_place},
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
///
/// A stream on the whole screen takes the keyboard from the canvas under it.
/// It comes back to where it was once the window is back, unless the mouse
/// brought that: a press lets the keyboard go.
pub(super) struct Pictures {
    /// Those that were drawn last, in their order.
    drawn: Mutex<Vec<Picture>>,
    stood: Stood,
    /// A stream had the whole screen when the canvas was drawn last.
    full_screen: AtomicBool,
    /// Where the keyboard was when that began.
    under_the_screen: Mutex<Option<Under>>,
    /// Where it goes once the window is back.
    goes_back: Mutex<Option<Next>>,
    /// The picture the keyboard is on, or was last: Tab comes to that one.
    pub(super) kept: Signal<Option<StreamName>>,
    /// The canvas was drawn once, or had something else on it before.
    drawn_once: AtomicBool,
    /// The button that brings streams back. The keyboard is led to it and not
    /// into the canvas, where the picture that went still fades.
    pub(super) bring_back: ElementRef,
}

/// What the canvas knows of one picture for as long as its cell lives.
#[derive(Clone)]
pub(super) struct Picture {
    stream: StreamName,
    pub(super) place: ElementRef,
    /// The stop of the keyboard on it, which there is beside others.
    pub(super) stop: ElementRef,
    pub(super) enters: Enters,
    /// Where the controls of its bar are.
    pub(super) controls: ControlPlaces,
    /// It came beside what was on the canvas.
    pub(super) came: bool,
}

impl Picture {
    fn new(stream: StreamName, came: bool) -> Self {
        Self {
            stream,
            place: ElementRef::new(),
            stop: ElementRef::new(),
            enters: Signal::new(None),
            controls: ControlPlaces::new(),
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

/// Where the keyboard was on the canvas when a stream took the whole screen.
#[derive(Clone, Copy)]
struct Under {
    /// `None` once there are no pictures.
    stream: Option<StreamName>,
    /// The control of its bar; `None` on the picture itself.
    control: Option<BarControl>,
}

impl Under {
    /// The same after the pictures in `now` took the place of those in `before`:
    /// others may come and go meanwhile.
    fn among(self, before: &[Picture], now: &[Picture]) -> Self {
        let [before, now] = [before, now]
            .map(|all| -> Vec<StreamName> { all.iter().map(|picture| picture.stream).collect() });
        let stays = |stream: &StreamName| now.contains(stream);
        if self.stream.as_ref().is_some_and(stays) {
            return self;
        }
        let on = before.iter().position(|it| Some(*it) == self.stream);
        Self {
            stream: on.and_then(|on| in_its_place(&before, on, &now)),
            control: None,
        }
    }

    /// The way there among the pictures in `now`, or to `bring_back`.
    fn leads_to(self, now: &[Picture], bring_back: &ElementRef) -> Next {
        onto(self.stream, self.control, (now, bring_back))
    }
}

/// Where the keyboard goes from what is not there any more.
enum Next {
    /// To a picture.
    Picture(ElementRef),
    /// Into the bar of a picture.
    Bar(Enters, End),
    /// To the button that brings streams back.
    BringBack(ElementRef),
}

impl Next {
    /// Leads the keyboard there, where it may be led: returns the place, where a
    /// bar does not bring it in itself.
    fn lead(self, model: &ShellModel) -> Option<ElementRef> {
        if !model.may_lead_the_keyboard() {
            return None;
        }
        match self {
            Self::Picture(stop) => Some(stop),
            Self::Bar(enters, end) => {
                // The bar may be away, or go with the pointer that keeps it.
                enters.set(Some(end));
                None
            }
            Self::BringBack(button) => Some(button),
        }
    }
}

fn has_the_keyboard(place: &ElementRef) -> bool {
    place.focus_visible_within_signal().get_untracked()
}

/// Where the keyboard goes from the pictures in `before`, or from the button
/// `bring_back` where there were none, when those in `now` take their place.
/// `None` where it stays, was elsewhere, or goes to the tile of `followed`.
fn leads_to(
    before: &[Picture],
    now: &[Picture],
    (bring_back, followed): (&ElementRef, Option<StreamName>),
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
        None if before.is_empty() && has_the_keyboard(bring_back) => Some(*others.first()?),
        None => return None,
    };
    Some(onto(next, None, (now, bring_back)))
}

/// The way to `control` of the picture of `stream` among `now`, or to that
/// picture. One that is alone is no stop: there it goes into the bar. Without that
/// picture it goes to the button `bring_back`.
fn onto(
    stream: Option<StreamName>,
    control: Option<BarControl>,
    (now, bring_back): (&[Picture], &ElementRef),
) -> Next {
    let Some(picture) = now.iter().find(|picture| Some(picture.stream) == stream) else {
        return Next::BringBack(bring_back.clone());
    };
    match control {
        Some(control) => Next::Bar(picture.enters.clone(), End::At(control)),
        None if now.len() > 1 => Next::Picture(picture.stop.clone()),
        None => Next::Bar(picture.enters.clone(), End::First),
    }
}

impl Pictures {
    /// `comes`: they come beside what is there, and not as the first thing.
    pub(super) fn new(comes: bool) -> Self {
        Self {
            drawn: Mutex::default(),
            stood: Stood::default(),
            full_screen: AtomicBool::new(false),
            under_the_screen: Mutex::default(),
            goes_back: Mutex::default(),
            kept: Signal::new(None),
            drawn_once: AtomicBool::new(comes),
            bring_back: ElementRef::new(),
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
        let turned = self.full_screen.swap(full_screen, Ordering::Relaxed) != full_screen;
        if turned {
            // The whole screen takes the clock away that would close it.
            model.close_opened(|_| true);
            if !full_screen {
                // The strip and the room are back too, wherever the pointer is.
                model.wait_for_a_move();
            }
        }
        // The clock that would close it goes with its picture.
        model.close_opened(
            |open| matches!(open, Opened::Picture(stream) if !streams.contains(&stream)),
        );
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
        let passed = model.keyboard_is_for_the_canvas();
        let under = self.under(&drawn, &now, full_screen);
        model.keyboard_is_under_the_screen(full_screen && under.is_some());
        let next = match under {
            _ if full_screen => None,
            // The mouse brought the window back, or the keyboard goes along
            // the strip, where a key pressed a button of a stream.
            Some(_) if !model.pressed_by_key() || followed.is_some() => None,
            Some(under) if turned => {
                // The toolkit gives the keyboard to nothing on the canvas
                // before that is laid out again.
                *self.goes_back() = Some(under.leads_to(&now, &self.bring_back));
                None
            }
            _ if passed => {
                let kept = self.kept.get_untracked();
                let kept = kept.filter(|kept| streams.contains(kept));
                let stream = kept.or(streams.first().copied());
                Some(onto(stream, None, (&now, &self.bring_back)))
            }
            _ => leads_to(&drawn, &now, (&self.bring_back, followed)),
        };
        *drawn = now;
        next?.lead(model)
    }

    fn goes_back(&self) -> MutexGuard<'_, Option<Next>> {
        let next = self.goes_back.lock();
        next.unwrap_or_else(PoisonError::into_inner)
    }

    /// A stream is about to take the whole screen: remembers where the keyboard
    /// is on the canvas. By the next drawing the canvas has lost it.
    pub(super) fn screen_is_taken(&self) {
        if self.full_screen.load(Ordering::Relaxed) {
            return;
        }
        let drawn = self.drawn();
        let picture = drawn
            .iter()
            .find(|picture| picture.has_the_keyboard(&drawn));
        *self.under_the_screen() = picture.map(|picture| Under {
            stream: Some(picture.stream),
            control: picture.controls.focused(),
        });
    }

    fn under_the_screen(&self) -> MutexGuard<'_, Option<Under>> {
        let under = self.under_the_screen.lock();
        under.unwrap_or_else(PoisonError::into_inner)
    }

    /// Where the keyboard was under the stream on the whole screen, once the
    /// pictures of `before` became those of `now`. It is kept while that is so.
    fn under(&self, before: &[Picture], now: &[Picture], full_screen: bool) -> Option<Under> {
        let mut under = self.under_the_screen();
        let is = under.take()?.among(before, now);
        if full_screen {
            *under = Some(is);
        }
        Some(is)
    }

    /// The picture of `stream`, one of those that are drawn.
    pub(super) fn of(&self, stream: StreamName) -> Option<Picture> {
        let drawn = self.drawn();
        drawn
            .iter()
            .find(|picture| picture.stream == stream)
            .cloned()
    }

    /// The pictures are laid out as they were drawn last. Returns where the
    /// keyboard goes that was here before the whole screen.
    pub(super) fn laid_out(&self, model: &ShellModel) -> Option<ElementRef> {
        let drawn = self.drawn();
        let under = || model.under_pointer(places(&drawn));
        if self.stood.changed(under) {
            model.wait_for_a_move();
            let brought = under().filter(|_| model.just_pointed(true));
            if let Some((stream, _)) = brought {
                model.pointer_goes_to(stream);
            }
        }
        let next = self.goes_back().take();
        next?.lead(model)
    }
}
