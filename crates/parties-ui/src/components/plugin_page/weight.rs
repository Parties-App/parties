//! How much each node adds to the picture of the thing in a scene that it lies in
//! ([`super::flights::reach`]), and when all of them are added up: whenever one was
//! laid out elsewhere or in another size, and before anything of that is painted.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::Stack,
    core::{ElementRef, RectObserver, Signal},
    node::{BoxShadow, Element as Built},
};
use parties_plugin_api::page::Element;

use super::{
    board::{PageBoard, locked},
    content::{Content, Inked},
    flights::reach::{Ink, Part, Screen},
    look::Look,
    scene::{Inside, Stage, Within, Zoom},
};
use crate::components::avatar::AvatarLook;

/// What is to be weighed again in a scene.
pub(super) struct Scales {
    is_due: AtomicBool,
    asks: Signal<u32>,
}

impl Default for Scales {
    fn default() -> Self {
        Self {
            is_due: AtomicBool::new(false),
            asks: Signal::new(0),
        }
    }
}

impl Scales {
    pub fn are_due(&self) {
        if !self.is_due.swap(true, Ordering::AcqRel) {
            self.asks.update(|count| *count = count.wrapping_add(1));
        }
    }
}

/// Of one node, for as long as it lies in something that lies in a scene.
#[derive(Default)]
pub(super) struct Weight {
    /// Of a node whose own place is not that of all there is of it.
    around: ElementRef,
    hung: Mutex<Option<Hung>>,
}

struct Hung {
    thing: Arc<str>,
    ink: Ink,
    is_around: bool,
    /// The thing knows it for as long as this is here.
    _part: Arc<Part>,
    _heard: RectObserver,
}

impl Weight {
    /// Where all there is of `node` is laid out, which is heard of from now on. `place`
    /// is its own place. `None` outside of a scene. What lies in something that cuts it
    /// counts as well: the toolkit reckons a picture as far as what is cut away begins.
    pub fn of(
        &self,
        (board, inked): (&PageBoard, Inked<'_>),
        look: &Look,
        within: &Within,
        place: &ElementRef,
    ) -> Option<ElementRef> {
        let inside = match within {
            Within::Thing(inside) => inside,
            _ => {
                *locked(&self.hung) = None;
                return None;
            }
        };
        // A slider lies in a row of its own, and all others have their place outermost.
        let element = &inked.seen.node().element;
        let is_around = matches!(element, Element::Slider(_));
        let place = if is_around { &self.around } else { place };
        let ring = match element {
            Element::Avatar(_) => AvatarLook::plain(0.0).ring,
            _ => 0.0,
        };
        let shadow = shadow(look);
        let is_painted = look.fill.is_some() || look.border.is_some();
        let ink = Ink {
            content: Content::of(inked),
            beyond: shadow.max(ring),
            framed: (is_painted && !is_around && *inked.seen.node().key == *inside.thing.0)
                .then_some(shadow),
        };
        self.hangs(board, inside, place, (ink, is_around));
        Some(place.clone())
    }

    fn hangs(
        &self,
        board: &PageBoard,
        inside: &Inside,
        place: &ElementRef,
        (ink, is_around): (Ink, bool),
    ) {
        let thing = &inside.thing.0;
        let mut hung = locked(&self.hung);
        let is_same =
            |had: &Hung| had.thing == *thing && (had.ink, had.is_around) == (ink, is_around);
        if hung.as_ref().is_some_and(is_same) {
            return;
        }
        let part = Part::new(place.clone(), ink);
        board.board().flights.has_part(thing, &part);
        let (whose, stage) = (Arc::downgrade(board.board()), Arc::downgrade(&inside.stage));
        let heard = place.add_rect_observer_before_paint(move |_| {
            let board = whose.upgrade();
            let is_weighed = board.is_some_and(|board| board.flights.is_weighed());
            if let Some(stage) = stage.upgrade().filter(|_| is_weighed) {
                stage.scales.are_due();
            }
        });
        // It may be another one in the place of the one before.
        if board.board().flights.is_weighed() {
            inside.stage.scales.are_due();
        }
        *hung = Some(Hung {
            thing: Arc::clone(thing),
            ink,
            is_around,
            _part: part,
            _heard: heard,
        });
    }
}

/// How far the shadow of a node leaves it, in the measure of its scene.
fn shadow(look: &Look) -> f32 {
    // The toolkit draws three deviations of a blur, and each is half of its length.
    let reach = |shadow: &BoxShadow| shadow.offset_y.abs() + 1.5 * shadow.blur;
    look.shadow.as_ref().map_or(0.0, reach)
}

/// Weighs what is in a scene whenever that is due. It is nothing that is seen.
pub(super) struct Weigher;

#[derive(Clone, PartialEq)]
pub(super) struct WeigherProps {
    pub board: PageBoard,
    pub stage: Arc<Stage>,
    /// With another one all of it is as much larger.
    pub zoom: Zoom,
}

impl Component for Weigher {
    type Props = WeigherProps;

    fn create(_ctx: &mut Ctx) -> Self {
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Built> {
        let props = ctx.props::<WeigherProps>();
        let scales = &props.stage.scales;
        scales.asks.get();
        scales.is_due.store(false, Ordering::Release);
        let window = ctx.window().info();
        let (width, height) = (window.resolved_width, window.resolved_height);
        let density = window.scale_factor;
        let screen = Screen {
            width: width * density,
            height: height * density,
            density,
        };
        props.board.board().weighs(screen);
        Stack::new()
            .absolute(0.0, 0.0, 0.0, 0.0)
            .pointer_events_none()
    }
}
