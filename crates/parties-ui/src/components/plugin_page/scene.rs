//! A scene: what lies in it has places in coordinates of its own, and all of it is
//! made larger or smaller to fit into the place the scene has.
//!
//! It is laid out as large as its coordinates say, and drawn as large as there is
//! room ([`Fit`]): so what lies in it need not hear of another size of the window.
//! Only what has a least size on the screen does, its texts and what is pressed in
//! it, and the pictures, which are made for the pixels they cover: they hear of it
//! in steps ([`Zoom`]).

use std::sync::{Arc, Mutex};

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::Stack,
    core::{ElementRef, RectObserver, Signal},
    layout::{StackAlignment, layout_kind::SizeBounds},
    node::{Element as Built, HitTestBehavior, transform::Transform2D},
};
use parties_plugin_api::page::Size;

use super::{
    board::{PageBoard, locked},
    cuts::Cuts,
    holders::{self, is_out_of_order, things},
    letters,
    look::Dressed,
    node::Drawing,
    place::{Placed, proportioned},
    tab_order::Ends,
    weight::{Scales, Weigher, WeigherProps},
};
use crate::components::surface::FILL;

/// Of what is smaller than this on the screen nothing is seen: a thing of 500 is a pixel
/// long. Nor is anything drawn smaller. At half of it the toolkit finds no way back
/// from what is drawn, and takes a press where that is laid out for one on it.
pub(super) const LEAST_SCALE: f32 = 0.002;

/// How the coordinates of a scene lie in its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fit {
    pub scale: f32,
    /// From the middle of the coordinates, laid out at the corner of the place, to
    /// the middle of the place.
    across: f32,
    down: f32,
}

impl Fit {
    /// As large as it can be with nothing cut, in the middle. `None` for a place in
    /// which nothing of it would be seen.
    pub fn of(scene: Size, (width, height): (f32, f32)) -> Option<Self> {
        let scale = (width / scene.width).min(height / scene.height);
        (scale.is_finite() && scale >= LEAST_SCALE).then(|| Self {
            scale,
            across: (width - scene.width) / 2.0,
            down: (height - scene.height) / 2.0,
        })
    }

    /// A point of the scene, both from the middle of its coordinates.
    pub fn of_screen(self, (x, y): (f32, f32)) -> (f32, f32) {
        (x * self.scale + self.across, y * self.scale + self.down)
    }

    /// The other way.
    pub fn of_scene(self, (x, y): (f32, f32)) -> (f32, f32) {
        ((x - self.across) / self.scale, (y - self.down) / self.scale)
    }

    fn transform(self) -> Transform2D {
        let moved = Transform2D::translate(self.across, self.down);
        moved.then(&Transform2D::scale_uniform(self.scale))
    }
}

/// How large something is drawn, in steps of which there are [`STEPS`] until it is
/// twice as large: with each other one all there is in the scene is drawn anew.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Zoom {
    /// At least so large: what has to have a least size goes by it.
    pub least: f32,
    /// At most so large: what is made for its pixels goes by it.
    pub most: f32,
}

const STEPS: f32 = 16.0;

impl Zoom {
    /// Outside of every scene.
    pub const NONE: Self = Self {
        least: 1.0,
        most: 1.0,
    };

    pub fn of(scale: f32) -> Self {
        let step = scale.max(f32::MIN_POSITIVE).log2() * STEPS;
        let at = |step: f32| (step / STEPS).exp2();
        Self {
            least: at(step.floor()),
            most: at(step.ceil()),
        }
    }

    /// How long something is laid out that is to be at least so long on the screen. In
    /// what is drawn too small to be read nothing has a least size either: a button
    /// in something that shrinks to nothing goes with it.
    pub fn laid_out(self, least: f32) -> f32 {
        if self.least < letters::SMALLEST {
            0.0
        } else {
            least / self.least
        }
    }

    /// Of something in it that is this much larger.
    fn times(self, scale: f32) -> Self {
        Self {
            least: self.least * scale,
            most: self.most * scale,
        }
    }
}

/// A scene as what lies in it knows it.
pub(super) struct Stage {
    /// Where it is in the window, with the room beside what is drawn.
    pub place: ElementRef,
    pub fit: Signal<Option<Fit>>,
    size: Mutex<Size>,
    pub scales: Scales,
    cut: Mutex<Option<Around>>,
}

/// What cuts a scene, for as long as it lies in that.
struct Around {
    cuts: Cuts,
    /// Any of them is laid out elsewhere, or in another size.
    _heard: Vec<RectObserver>,
}

impl Stage {
    pub fn new(size: Size) -> Arc<Self> {
        Arc::new(Self {
            place: ElementRef::new(),
            fit: Signal::new(None),
            size: Mutex::new(size),
            scales: Scales::default(),
            cut: Mutex::default(),
        })
    }

    fn fits(&self) {
        let (width, height) = (self.place.width(), self.place.height());
        if width <= 0.0 || height <= 0.0 {
            // A window that is put away: what is in the scene stays as it was.
            return;
        }
        let fit = Fit::of(self.size(), (width, height));
        if self.fit.with_untracked(|had| *had != fit) {
            self.fit.set(fit);
            self.scales.are_due();
        }
    }

    /// It lies in these.
    fn is_cut_by(self: &Arc<Self>, cuts: &Cuts) {
        let mut cut = locked(&self.cut);
        if cut.as_ref().is_some_and(|had| had.cuts == *cuts) {
            return;
        }
        let hears = |place: &ElementRef| {
            let stage = Arc::downgrade(self);
            place.add_rect_observer_before_paint(move |_| {
                if let Some(stage) = stage.upgrade() {
                    stage.scales.are_due();
                }
            })
        };
        *cut = Some(Around {
            _heard: cuts.places().map(hears).collect(),
            cuts: cuts.clone(),
        });
        self.scales.are_due();
    }

    /// What it lies in. `None` before it was drawn.
    pub fn cuts(&self) -> Option<Cuts> {
        locked(&self.cut).as_ref().map(|around| around.cuts.clone())
    }

    pub fn size(&self) -> Size {
        *locked(&self.size)
    }
}

/// In what something lies.
#[derive(Clone)]
pub(super) enum Within {
    /// In no scene, and with this around it.
    Page(Cuts),
    /// Directly in a scene: it has a place there.
    Scene(Arc<Stage>, Zoom),
    /// In something that lies in one.
    Thing(Inside),
}

/// What something in a scene knows of what it lies in.
#[derive(Clone)]
pub(super) struct Inside {
    pub stage: Arc<Stage>,
    /// What lies directly in the scene, with its key.
    pub thing: (Arc<str>, ElementRef),
    pub zoom: Zoom,
    /// How much is seen of what the thing holds, as far as it is not faded as a whole.
    pub pale: f32,
    /// Something of it is seen.
    pub is_seen: bool,
    /// It is on its way to another size.
    pub is_growing: bool,
}

impl PartialEq for Within {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Page(one), Self::Page(other)) => one == other,
            (Self::Scene(one, zoom), Self::Scene(other, its)) => {
                Arc::ptr_eq(one, other) && zoom == its
            }
            (Self::Thing(one), Self::Thing(other)) => {
                Arc::ptr_eq(&one.stage, &other.stage)
                    && one.thing.0 == other.thing.0
                    && one.zoom == other.zoom
                    && one.pale.to_bits() == other.pale.to_bits()
                    && one.is_seen == other.is_seen
                    && one.is_growing == other.is_growing
            }
            _ => false,
        }
    }
}

impl Inside {
    /// What lies in the thing with this key, which is `scale` as large as it is.
    pub fn of(
        (stage, zoom): (&Arc<Stage>, Zoom),
        thing: (&Arc<str>, &ElementRef),
        (scale, is_growing): (f32, bool),
        (pale, is_seen): (f32, bool),
    ) -> Self {
        Self {
            stage: Arc::clone(stage),
            thing: (Arc::clone(thing.0), thing.1.clone()),
            zoom: zoom.times(scale),
            pale,
            is_seen,
            is_growing,
        }
    }
}

/// The place of a scene, with what lies in it once it is known how large that is.
pub(super) fn scene(of: &Drawing<'_>, size: Size, stage: &Arc<Stage>) -> Built {
    *locked(&stage.size) = size;
    if let Within::Page(cuts) = &of.within {
        stage.is_cut_by(cuts);
    }
    let heard = Arc::downgrade(stage);
    // Before anything is painted: no frame has the scene as large as the window was.
    stage.place.observe_rect_before_paint(move |_| {
        if let Some(stage) = heard.upgrade() {
            stage.fits();
        }
    });
    if stage.place.is_attached() {
        stage.fits();
    }
    let fit = stage.fit.get();
    if let Some(fit) = fit {
        let board = of.board.board();
        if board.flights.zooms(of.key, stage, Zoom::of(fit.scale)) {
            board.asks_for_turn();
        }
    }
    let all = fit.map(|fit| {
        let props = ThingsProps {
            board: of.board.clone(),
            key: Arc::clone(of.key),
            stage: Arc::clone(stage),
            zoom: Zoom::of(fit.scale),
            wakes: of.seen.wakes,
        };
        let weigher = WeigherProps {
            board: of.board.clone(),
            stage: Arc::clone(stage),
            zoom: props.zoom,
        };
        Stack::new()
            .absolute(0.0, 0.0, size.width, size.height)
            .overflow_visible()
            .transform(fit.transform())
            .child(Built::component_keyed::<Things>("things", props))
            .child(Built::component_keyed::<Weigher>("weigher", weigher))
    });
    let place = Stack::new()
        .ref_element(stage.place.clone())
        .stack_align(StackAlignment::TopStart)
        .overflow_visible()
        .width(FILL)
        .height(FILL)
        .with_children(all);
    let sides = proportioned(of.sides, (size.width, size.height));
    let around = Stack::new()
        .padding_custom(holders::padding(&of.node.style))
        .sized(sides)
        .dressed(of)
        // How large that is says nothing of how large the scene is.
        .child(place.drop_outside(SizeBounds::new()));
    holders::called(around, of)
}

/// All that lies in a scene: another size of the window is none for it.
struct Things {
    ends: Arc<Ends>,
}

#[derive(Clone, PartialEq)]
struct ThingsProps {
    board: PageBoard,
    key: Arc<str>,
    stage: Arc<Stage>,
    zoom: Zoom,
    /// How often the page had the scene drawn anew.
    wakes: u32,
}

impl PartialEq for Stage {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Component for Things {
    type Props = ThingsProps;

    fn create(ctx: &mut Ctx) -> Self {
        let ThingsProps { board, key, .. } = ctx.props::<ThingsProps>();
        // What the toolkit has not had before is at once where it goes.
        board.board().flights.mounts(key);
        board.board().asks_for_turn();
        Self {
            ends: Arc::default(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Built> {
        let ThingsProps {
            board,
            key,
            stage,
            zoom,
            ..
        } = ctx.props::<ThingsProps>().clone();
        let size = stage.size();
        let is_out_of_order = is_out_of_order(&board, &key);
        // What lies between two things is not on either: what is behind gets it.
        let place = Stack::new()
            .size(size.width, size.height)
            .stack_align(StackAlignment::Center)
            .overflow_visible()
            .hit_test(HitTestBehavior::ContentOnly);
        let things = things(&board, &key, &Within::Scene(stage, zoom));
        if is_out_of_order {
            self.ends.around(place, things, ctx, (&board, &key))
        } else {
            place.with_children(things)
        }
    }
}
