//! The canvas of a voice room: what has the place of its tiles, and the strip of the
//! room's streams and people under it ([`super::stream_strip`]).
//!
//! The pictures of the streams ([`super::stream_canvas`]) and the page of an activity
//! ([`super::activity_page`]) lie beside each other: the page in a column at the right
//! ([`page_column`]), the pictures in what is left. Alone each has all of it. Where
//! there is room for one only what was opened last is drawn ([`OnCanvas`]), and
//! whoever owns the state hears of it, for nothing is received that is not drawn.
//!
//! Each of the two keeps its place in the tree whatever becomes of the other, so that
//! a page is not drawn anew, and keeps the keyboard, when a picture comes beside it.
//!
//! While a stream or the page has the whole screen the window is as large as the
//! monitor, which is no size of the canvas: what lies under it stays as it was
//! ([`InWindow`]). The place of the page is empty while it is there: what draws a page
//! is made for one view of it.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, FocusHandle},
    },
    components::{Column, Row, Stack},
    core::ElementRef,
    node::Element,
};

use super::{
    activity_page::{PageFrame, PageFrameProps},
    stream_canvas::{StreamCanvas, StreamCanvasProps},
    stream_strip::{GAP, STRIP, StreamStrip, StreamStripProps},
    surface::FILL,
};
use crate::{
    model::{
        ActivityPage, CANVAS_GAP, OnCanvas, StreamName, StreamSource, UserId, VoiceRoom,
        page_column, strip_tiles_from,
    },
    view_model::{ShellModel, watched::lock},
};

/// What has taken the place of the tiles of `room`, in a stage of `size`: the page of an
/// activity, and the streams that are watched.
pub(super) fn in_place_of_tiles(
    model: &ShellModel,
    room: &VoiceRoom,
    (me, size): (UserId, (f32, f32)),
) -> Option<Element> {
    let watched = [model.canvas(), model.popped_out()].concat();
    let is_watched = watched.into_iter().any(|name| room.stream(name).is_some());
    let is_taken = page_in(model, room).is_some() || is_watched;
    is_taken.then(|| {
        let props = RoomCanvasProps {
            model: model.clone(),
            me,
            room: room.clone(),
            size,
        };
        Element::component_keyed::<RoomCanvas>("room-canvas", props)
    })
}

/// The page that is open on the canvas of `room`.
fn page_in(model: &ShellModel, room: &VoiceRoom) -> Option<Arc<ActivityPage>> {
    let page = model.activity_page();
    page.filter(|page| page.fills(model.switcher().view, room.id))
}

#[derive(Clone, PartialEq)]
struct RoomCanvasProps {
    model: ShellModel,
    me: UserId,
    room: VoiceRoom,
    /// That of the canvas and the strip.
    size: (f32, f32),
}

struct RoomCanvas {
    focus: FocusHandle,
    in_window: Mutex<InWindow>,
    /// It was drawn once: what comes after that comes beside something.
    was_drawn: AtomicBool,
    drawn: Mutex<OnCanvas>,
    page: ElementRef,
    pictures: ElementRef,
    /// Where the keyboard goes once it is laid out.
    goes: Mutex<Option<ElementRef>>,
}

/// The size the canvas has in the window while that is as large as the monitor.
#[derive(Default)]
struct InWindow {
    size: Option<(f32, f32)>,
    /// What it would have on the whole screen. The state leaves that before the window
    /// does.
    on_screen: Option<(f32, f32)>,
}

impl InWindow {
    /// The size that counts, when the window has room for `size`. A minimised window
    /// may have none at all.
    fn size_for(&mut self, size: (f32, f32), full_screen: bool) -> (f32, f32) {
        let has_size = size.0 > 0.0 && size.1 > 0.0;
        if full_screen && has_size {
            self.on_screen = Some(size);
        }
        let is_left = has_size && !full_screen && self.on_screen != Some(size);
        if is_left {
            self.on_screen = None;
            self.size = Some(size);
        }
        self.size.unwrap_or(size)
    }
}

impl Component for RoomCanvas {
    type Props = RoomCanvasProps;

    fn create(ctx: &mut Ctx) -> Self {
        Self {
            focus: ctx.focus_handle(),
            in_window: Mutex::default(),
            was_drawn: AtomicBool::new(false),
            drawn: Mutex::default(),
            page: ElementRef::new(),
            pictures: ElementRef::new(),
            goes: Mutex::default(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let props = ctx.props::<RoomCanvasProps>().clone();
        let RoomCanvasProps {
            model, room, size, ..
        } = &props;
        let page = page_in(model, room);
        let mut streams = model.canvas();
        streams.retain(|name| room.stream(*name).is_some());

        let full_screen = model.full_screen().is_some();
        let in_window = lock(&self.in_window).size_for(*size, full_screen);
        let column = page_column(in_window.0);
        model.canvas_is_drawn(|drawn| drawn.holds_both = column.is_some());
        let opened_last = page.as_ref().map(|page| page.opened_last);
        let drawn = OnCanvas::of(opened_last, !streams.is_empty(), column.is_some());
        self.hands_the_keyboard_on(model, drawn);

        let mut shared = room.streams.iter();
        let has_strip = page.is_none() || shared.any(|it| it.source != StreamSource::Music);
        let under = if has_strip { STRIP + GAP } else { 0.0 };
        let column = column.filter(|_| drawn.page && drawn.pictures);
        let strip = has_strip.then(|| strip(&props, page.is_some(), (streams, drawn.pictures)));

        // Without a page the streams in windows of their own have something to say here.
        let pictures = (drawn.pictures || page.is_none()).then(|| {
            let beside = column.map_or(0.0, |column| column + CANVAS_GAP);
            let canvas = StreamCanvasProps {
                model: model.clone(),
                room: room.clone(),
                size: ((size.0 - beside).max(0.0), (size.1 - under).max(0.0)),
                comes: self.was_drawn.load(Ordering::Relaxed),
            };
            Stack::new()
                .key("pictures-place")
                .ref_element(self.pictures.clone())
                .flex(1.0)
                .height(FILL)
                .child(Element::component_keyed::<StreamCanvas>(
                    "stream-canvas",
                    canvas,
                ))
        });
        let page = page.filter(|_| drawn.page).map(|page| {
            // By its activity: a page that is opened again stays in its frame.
            let key = format!("activity-page-{}", page.activity.id);
            let size = (
                column.unwrap_or(in_window.0),
                (in_window.1 - under).max(0.0),
            );
            let frame = (!page.full_screen).then(|| PageFrameProps {
                model: model.clone(),
                page,
                size,
            });
            let frame = frame.map(|frame| Element::component_keyed::<PageFrame>(key, frame));
            let place = Stack::new()
                .key("page-place")
                .ref_element(self.page.clone())
                .height(FILL)
                .with_children(frame);
            match column {
                Some(column) => place.width(column),
                None => place.flex(1.0),
            }
        });
        self.was_drawn.store(true, Ordering::Relaxed);
        let places = Row::new().width(FILL).spacing(CANVAS_GAP);
        let places = places.height((size.1 - under).max(0.0));
        Column::new()
            .width(FILL)
            .flex(1.0)
            .spacing(GAP)
            .child(places.with_children(pictures).with_children(page))
            .with_children(strip)
    }

    fn after_layout(&self) {
        if let Some(to) = lock(&self.goes).take() {
            self.focus.focus_onward();
            self.focus.focus_visible(&to);
        }
    }
}

impl RoomCanvas {
    /// The keyboard goes from a page that is not drawn any more to the pictures, and the
    /// other way round. Where a key pressed a button of a stream, it goes along with
    /// that stream into the strip.
    fn hands_the_keyboard_on(&self, model: &ShellModel, now: OnCanvas) {
        let before = std::mem::replace(&mut *lock(&self.drawn), now);
        let to = if before.page && !now.page && now.pictures {
            (&self.page, &self.pictures)
        } else if before.pictures && !now.pictures && now.page {
            (&self.pictures, &self.page)
        } else {
            return;
        };
        let (from, to) = to;
        let had_it = from.focus_visible_within_signal().get_untracked();
        if had_it && model.followed_by_the_keyboard().is_none() && model.may_lead_the_keyboard() {
            *lock(&self.goes) = Some(to.clone());
        }
    }
}

/// The strip under the canvas, which has the `streams`, where they `have_room`.
fn strip(
    props: &RoomCanvasProps,
    has_page: bool,
    (streams, have_room): (Vec<StreamName>, bool),
) -> Element {
    let (on_canvas, without_room) = if have_room {
        (streams, Vec::new())
    } else {
        (Vec::new(), streams)
    };
    let strip = StreamStripProps {
        model: props.model.clone(),
        me: props.me,
        room: props.room.clone(),
        on_canvas,
        without_room,
        apart: props.model.popped_out(),
        tiles_from: strip_tiles_from(has_page),
        width: props.size.0,
    };
    Element::component_keyed::<StreamStrip>("stream-strip", strip)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: (f32, f32) = (832.0, 752.0);
    const SCREEN: (f32, f32) = (1952.0, 1300.0);

    #[test]
    fn under_a_stream_on_the_whole_screen_the_canvas_keeps_its_size() {
        let mut in_window = InWindow::default();
        assert_eq!(in_window.size_for(WINDOW, false), WINDOW);
        for (size, full_screen) in [
            // The state goes there before the window does, and comes back before it.
            (WINDOW, true),
            (SCREEN, true),
            (SCREEN, false),
            (WINDOW, false),
        ] {
            assert_eq!(in_window.size_for(size, full_screen), WINDOW);
        }
        // A window that becomes that large by itself is that large.
        assert_eq!(in_window.size_for(SCREEN, false), SCREEN);
    }

    #[test]
    fn a_window_of_no_size_changes_nothing() {
        let mut in_window = InWindow::default();
        in_window.size_for(WINDOW, false);
        assert_eq!(in_window.size_for((0.0, 0.0), false), WINDOW);
        assert_eq!(in_window.size_for((0.0, 0.0), true), WINDOW);
        assert_eq!(in_window.size_for(SCREEN, false), SCREEN);
    }
}
