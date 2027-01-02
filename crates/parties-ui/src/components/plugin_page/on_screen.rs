//! Where on the screen something in a scene is drawn, and what of it is under a
//! point there.
//!
//! The toolkit knows where it is laid out: with everything else of its scene, each
//! thing in the middle of it. What stands beside something, and what follows a
//! pointer, has to go by where it is drawn.

use std::sync::{Arc, OnceLock};

use lurq::{
    app::ctx::{Ctx, Overlay},
    components::Rect,
    core::{ElementRef, RectObserver, Signal},
    layout::layout_kind::SizeBounds,
    node::Element as Built,
};

use super::{
    board::PageBoard,
    node::{Drawing, NodeView},
    pose::{Pose, Way},
    scene::{Fit, Inside, Stage, Within},
};

/// In pixels of the window. Beside what is smaller nothing stands.
const LEAST_SEEN: f32 = 1.0;

/// Where a node is laid out, for what stands beside it.
pub(super) struct Standing {
    /// From the middle of its scene, with its sides.
    laid_out: Signal<[f32; 4]>,
    heard: OnceLock<RectObserver>,
    probe: ElementRef,
}

impl Standing {
    pub fn new(ctx: &mut Ctx) -> Self {
        Self {
            laid_out: ctx.signal([0.0; 4]),
            heard: OnceLock::new(),
            probe: ElementRef::new(),
        }
    }

    /// The one that asks is drawn again when `place` is laid out elsewhere in the
    /// scene, in the same picture.
    fn hears(&self, place: &ElementRef, stage: &Arc<Stage>) {
        self.heard.get_or_init(|| {
            let (laid_out, scene) = (self.laid_out.clone(), stage.place.clone());
            place.add_rect_observer_before_paint(move |rect| {
                let (left, top) = (rect.x - scene.x(), rect.y - scene.y());
                let now = [left, top, rect.width, rect.height];
                if laid_out.with_untracked(|had| *had != now) {
                    laid_out.set(now);
                }
            })
        });
        self.laid_out.get();
    }
}

/// What an overlay stands beside.
pub(super) struct Beside {
    anchor: ElementRef,
    /// In the place of something in a scene: nothing that is seen, laid out where
    /// that is drawn.
    probe: Option<Built>,
    by: Option<ElementRef>,
    pub width: f32,
}

impl Beside {
    /// The place of a node, which has so much padding at its left and its top. `None`
    /// while it is on its way: it is drawn anew once it is there.
    pub fn of(view: &NodeView, of: &Drawing<'_>, padding: (f32, f32)) -> Option<Self> {
        let place = view.place();
        let Within::Thing(inside) = &of.within else {
            return Some(Self {
                width: place.width(),
                anchor: place,
                probe: None,
                by: None,
            });
        };
        let (board, now) = (of.board.board(), of.board.board().turns.now());
        if board.flights.tells_when_there(&inside.thing.0, of.key, now) {
            return None;
        }
        view.stands.hears(&place, &inside.stage);
        // Asked so that it hears of another size of the window.
        let fit = inside.stage.fit.get()?;
        let pose = board.flights.of(&inside.thing.0)?.pose(now);
        let [left, top, right, bottom] = inside.stage.drawn(fit, pose, sides_of(&place));
        let (width, height) = (right - left, bottom - top);
        // Nobody sees it, and the toolkit takes what has no size for not there.
        if width.max(height) < LEAST_SEEN {
            return None;
        }
        let (left, top) = (left - place.x() - padding.0, top - place.y() - padding.1);
        let probe = Rect::new(width, height)
            .ref_element(view.stands.probe.clone())
            .absolute(left, top, width, height)
            .pointer_events_none()
            .drop_outside(SizeBounds::new());
        Some(Self {
            // The thing itself can be laid out where nobody sees it.
            anchor: inside.stage.place.clone(),
            probe: Some(probe.into()),
            by: Some(view.stands.probe.clone()),
            width,
        })
    }

    /// `overlay` beside it, and what is to lie in the node for that.
    pub fn put(self, overlay: Overlay) -> (Overlay, Option<Built>) {
        let overlay = overlay.anchor(self.anchor);
        let overlay = match self.by {
            Some(by) => overlay.placed_by(by),
            None => overlay,
        };
        (overlay, self.probe)
    }
}

impl Stage {
    /// The middle of the scene and of each thing in it, where they are laid out.
    fn middle(&self) -> (f32, f32) {
        let (place, size) = (&self.place, self.size());
        (place.x() + size.width / 2.0, place.y() + size.height / 2.0)
    }

    /// The box around what is drawn of something that is laid out there: its left and
    /// its upper side, its right and its lower.
    fn drawn(&self, fit: Fit, pose: Pose, [left, top, right, bottom]: [f32; 4]) -> [f32; 4] {
        let middle = self.middle();
        let (left, right) = (left - middle.0, right - middle.0);
        let (top, bottom) = (top - middle.1, bottom - middle.1);
        let corners = [(left, top), (right, top), (left, bottom), (right, bottom)];
        let corners = corners.map(|corner| fit.of_screen(pose.in_scene(corner)));
        let [across, down] = [corners.map(|(x, _)| x), corners.map(|(_, y)| y)];
        let least = |all: [f32; 4]| all.into_iter().fold(f32::INFINITY, f32::min);
        let most = |all: [f32; 4]| all.into_iter().fold(f32::NEG_INFINITY, f32::max);
        [
            least(across) + middle.0,
            least(down) + middle.1,
            most(across) + middle.0,
            most(down) + middle.1,
        ]
    }

    /// How far something that is laid out there gets beyond its scene on this way, or beyond
    /// anything that cuts that: at its left and its upper side, its right and its lower.
    /// Less than nothing is how far it stays within all of them.
    pub fn beyond(&self, way: &Way, sides: [f32; 4]) -> [f32; 4] {
        let mut most = [f32::NEG_INFINITY; 4];
        let Some((fit, cuts)) = self.fit.get_untracked().zip(self.cuts()) else {
            return most;
        };
        let drawn = way.ends().map(|pose| self.drawn(fit, pose, sides));
        for holder in cuts.all().chain([sides_of(&self.place)]) {
            for one in drawn {
                most[0] = most[0].max(holder[0] - one[0]);
                most[1] = most[1].max(holder[1] - one[1]);
                most[2] = most[2].max(one[2] - holder[2]);
                most[3] = most[3].max(one[3] - holder[3]);
            }
        }
        most
    }
}

/// The left and the upper side of something, its right and its lower.
pub(super) fn sides_of(place: &ElementRef) -> [f32; 4] {
    let (x, y, width, height) = place.rect();
    [x, y, x + width, y + height]
}

impl Inside {
    /// Where the point of the window would be if it moved with what is drawn of the
    /// thing just now back to where that is laid out.
    pub fn under(&self, board: &PageBoard, point: (f32, f32)) -> Option<(f32, f32)> {
        let board = board.board();
        let pose = board.flights.of(&self.thing.0)?.pose(board.turns.now());
        let fit = self.stage.fit.get_untracked()?;
        let middle = self.stage.middle();
        let point = (point.0 - middle.0, point.1 - middle.1);
        let (x, y) = pose.of_thing(fit.of_scene(point))?;
        Some((x + middle.0, y + middle.1))
    }
}
