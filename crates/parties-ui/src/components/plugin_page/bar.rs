//! The bar of a scroll in a scene. The toolkit has one of its own for every scroll, but
//! draws it with the scene and takes the pointer for it where that is laid out: so a
//! press elsewhere would pull it. This one lies in what is scrolled, goes along with
//! it, and is pulled where it is drawn.

use std::sync::{Arc, Mutex};

use lurq::{
    app::{component::Component, ctx::Ctx, events::DragEvent},
    components::{Rect, Stack},
    core::{ElementRef, RectObserver, Signal},
    layout::{
        layout_kind::ScrollState,
        scrollbar::{ScrollBarStyle, compute_vertical_scrollbar},
    },
    node::Element as Built,
};
use parties_plugin_api::page::Axis;

use super::{
    board::{PageBoard, locked},
    scene::Inside,
};

/// What is scrolled, and how far.
pub(super) struct Rail {
    pub state: ScrollState,
    /// All that is scrolled.
    pub content: ElementRef,
    /// Of the scroll itself.
    place: ElementRef,
    axis: Axis,
    along: Signal<Along>,
    /// By so much a pointer that pulls the thumb is from where that begins.
    beside: Mutex<Option<f32>>,
    heard: Mutex<Vec<RectObserver>>,
}

/// Along the axis of a scroll.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Along {
    offset: f32,
    seen: f32,
    all: f32,
    /// How much is seen across it: the bar lies at the far side of that.
    across: f32,
}

/// Where the thumb begins in what is seen, and how long it is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Thumb {
    begins: f32,
    long: f32,
    /// As far as it can go.
    way: f32,
}

impl Rail {
    pub fn new(axis: Axis, place: ElementRef) -> Arc<Self> {
        let rail = Arc::new(Self {
            state: ScrollState::new(),
            content: ElementRef::new(),
            place,
            axis,
            along: Signal::new(Along::default()),
            beside: Mutex::new(None),
            heard: Mutex::default(),
        });
        let hears = |place: &ElementRef| {
            let rail = Arc::downgrade(&rail);
            // What is scrolled lies elsewhere with each step: in the same picture the
            // bar does.
            place.add_rect_observer_before_paint(move |_| {
                if let Some(rail) = rail.upgrade() {
                    rail.goes_along();
                }
            })
        };
        *locked(&rail.heard) = vec![hears(&rail.content), hears(&rail.place)];
        rail
    }

    pub fn is_along(&self, axis: Axis) -> bool {
        self.axis == axis
    }

    fn goes_along(&self) {
        let state = &self.state;
        let (offset, seen, all, across) = match self.axis {
            Axis::Horizontal => (
                state.scroll_left(),
                state.viewport_width(),
                state.content_width(),
                state.viewport_height(),
            ),
            Axis::Vertical => (
                state.scroll_y(),
                state.viewport_height(),
                state.content_height(),
                state.viewport_width(),
            ),
        };
        let now = Along {
            offset,
            seen,
            all,
            across,
        };
        if self.along.with_untracked(|had| *had != now) {
            self.along.set(now);
        }
    }

    fn scrolls_to(&self, offset: f32) {
        match self.axis {
            Axis::Horizontal => self.state.set_scroll_left(offset, 0.0),
            Axis::Vertical => self.state.set_scroll_left(0.0, offset),
        }
    }

    /// The pointer takes hold of it at this point of what is seen. Beside the thumb it
    /// goes on by as much as is seen.
    fn is_gripped(&self, at: f32, style: &ScrollBarStyle) {
        let along = self.along.get_untracked();
        let Some(thumb) = along.thumb(style) else {
            return;
        };
        let beside = at - thumb.begins;
        let is_on_thumb = (0.0..=thumb.long).contains(&beside);
        *locked(&self.beside) = is_on_thumb.then_some(beside);
        if !is_on_thumb {
            self.scrolls_to(along.offset + along.seen.copysign(beside));
        }
    }

    fn is_pulled(&self, at: f32, style: &ScrollBarStyle) {
        let along = self.along.get_untracked();
        let (beside, thumb) = (*locked(&self.beside), along.thumb(style));
        if let Some((beside, thumb)) = beside.zip(thumb).filter(|(_, thumb)| thumb.way > 0.0) {
            let part = (at - beside - style.resolved_end_inset()) / thumb.way;
            self.scrolls_to(part * (along.all - along.seen));
        }
    }
}

impl Along {
    /// As the toolkit has it, and `None` where all is seen.
    fn thumb(self, style: &ScrollBarStyle) -> Option<Thumb> {
        let Self {
            offset, seen, all, ..
        } = self;
        let bar = compute_vertical_scrollbar(style, 0.0, 0.0, 0.0, seen, all, offset)?;
        Some(Thumb {
            begins: bar.thumb_y,
            long: bar.thumb_height,
            way: bar.track_height - bar.thumb_height,
        })
    }
}

/// The bar of a scroll as it is drawn.
pub(super) struct Bar;

#[derive(Clone)]
pub(super) struct BarProps {
    pub board: PageBoard,
    pub inside: Inside,
    pub rail: Arc<Rail>,
    pub style: ScrollBarStyle,
    /// How far from the corner of what is scrolled all that lies in it begins.
    pub padding: (f32, f32),
}

impl PartialEq for BarProps {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.rail, &other.rail)
            && self.style == other.style
            && self.padding == other.padding
            && self.inside.thing.0 == other.inside.thing.0
    }
}

impl Component for Bar {
    type Props = BarProps;

    fn create(_ctx: &mut Ctx) -> Self {
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Built> {
        let BarProps {
            board,
            inside,
            rail,
            style,
            padding,
        } = ctx.props::<BarProps>().clone();
        let along = rail.along.get();
        let Some(thumb) = along.thumb(&style) else {
            return Built::from(Stack::new().absolute(0.0, 0.0, 0.0, 0.0));
        };
        let across = along.across - style.width - style.resolved_edge_inset();
        let laid = |begins: f32, long: f32, across: f32| match rail.axis {
            Axis::Horizontal => [begins, across, long, style.width],
            Axis::Vertical => [across, begins, style.width, long],
        };
        let [x, y, width, height] = laid(thumb.begins, thumb.long, 0.0);
        let drawn = Rect::new(width, height)
            .absolute(x, y, width, height)
            .background(style.thumb_color)
            .rounded(style.thumb_radius)
            .pointer_events_none();
        let at = {
            let rail = Arc::clone(&rail);
            move |event: &DragEvent| {
                let (x, y) = inside.under(&board, (event.x, event.y))?;
                Some(match rail.axis {
                    Axis::Horizontal => x - rail.place.x(),
                    Axis::Vertical => y - rail.place.y(),
                })
            }
        };
        let (pulled, pulled_at, its) = (Arc::clone(&rail), at.clone(), style.clone());
        let [x, y, width, height] = laid(along.offset, along.seen, across);
        Stack::new()
            .absolute(x - padding.0, y - padding.1, width, height)
            .finger_drags(true)
            .on_drag_start(move |event: DragEvent| {
                if let Some(at) = at(&event) {
                    rail.is_gripped(at, &style);
                }
            })
            .on_drag_move(move |event: DragEvent| {
                if let Some(at) = pulled_at(&event) {
                    pulled.is_pulled(at, &its);
                }
            })
            .child(drawn)
            .into()
    }
}
