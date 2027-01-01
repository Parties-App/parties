//! Where on the screen something in a scene is drawn, and what of it is under a
//! point there.
//!
//! The toolkit knows where it is laid out: with everything else of its scene, each
//! thing in the middle of it. What stands beside something, and what follows a
//! pointer, has to go by where it is drawn.

use lurq::{
    app::ctx::Overlay, components::Rect, core::ElementRef, layout::layout_kind::SizeBounds,
    node::Element as Built,
};

use super::{
    node::{Drawing, NodeView},
    pose::Pose,
    scene::{Fit, Inside, Within},
};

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
        // Asked so that it hears of another size of the window.
        let fit = inside.stage.fit.get()?;
        let pose = board.flights.of(&inside.thing.0)?.pose(now);
        let [left, top, width, height] = inside.drawn(fit, pose, &place);
        let (left, top) = (left - place.x() - padding.0, top - place.y() - padding.1);
        let probe = Rect::new(width, height)
            .ref_element(view.probe())
            .absolute(left, top, width, height)
            .pointer_events_none()
            .drop_outside(SizeBounds::new());
        Some(Self {
            // The thing itself can be laid out where nobody sees it.
            anchor: inside.stage.place.clone(),
            probe: Some(probe.into()),
            by: Some(view.probe()),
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

impl Inside {
    /// The middle of the scene and of each thing in it, where they are laid out.
    fn middle(&self) -> (f32, f32) {
        let (place, size) = (&self.stage.place, self.stage.size());
        (place.x() + size.width / 2.0, place.y() + size.height / 2.0)
    }

    /// The box around what is drawn of something laid out at `place`: its corner and
    /// its sides.
    fn drawn(&self, fit: Fit, pose: Pose, place: &ElementRef) -> [f32; 4] {
        let middle = self.middle();
        let (left, top) = (place.x() - middle.0, place.y() - middle.1);
        let (right, bottom) = (left + place.width(), top + place.height());
        let corners = [(left, top), (right, top), (left, bottom), (right, bottom)];
        let corners = corners.map(|corner| fit.of_screen(pose.in_scene(corner)));
        let [across, down] = [corners.map(|(x, _)| x), corners.map(|(_, y)| y)];
        let least = |all: [f32; 4]| all.into_iter().fold(f32::INFINITY, f32::min);
        let most = |all: [f32; 4]| all.into_iter().fold(f32::NEG_INFINITY, f32::max);
        let (x, y) = (least(across), least(down));
        let (width, height) = (most(across) - x, most(down) - y);
        [x + middle.0, y + middle.1, width, height]
    }

    /// Where the point of the window would be if it moved with what is drawn back to
    /// where that is laid out.
    pub fn laid_out(&self, pose: Pose, point: (f32, f32)) -> Option<(f32, f32)> {
        let fit = self.stage.fit.get_untracked()?;
        let middle = self.middle();
        let point = (point.0 - middle.0, point.1 - middle.1);
        let (x, y) = pose.of_thing(fit.of_scene(point))?;
        Some((x + middle.0, y + middle.1))
    }
}
