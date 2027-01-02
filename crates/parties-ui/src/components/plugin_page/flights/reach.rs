//! How large the picture is that the graphics card needs of a thing that is faded as
//! a whole: all that is drawn of it and of what lies in it, also where that leaves it.
//!
//! The toolkit says how large each node is once the page was laid out. That is before
//! anything of it is painted, so nothing is painted with more than there is room for.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};

use lurq::core::ElementRef;

use super::super::{
    board::locked,
    content::Content,
    pose::{Pose, Way},
};

/// A picture is made for so many pixels of the screen and the multiples of it.
const STEP: f32 = 64.0;
/// What is drawn beside a node in pixels of the window that the page does not ask for:
/// the ring of the keyboard, and letters that lean out of their line.
pub(super) const BESIDE: f32 = 8.0;
/// So far beside each thing the toolkit draws for an edge that is smooth. It reckons
/// that where the thing is laid out, so what is drawn larger has more of it.
const EDGE: f32 = 2.0;
const BYTES_OF_PIXEL: f32 = 4.0;
/// That edge alone may be cut, where it is no wider than this: a picture is smaller by less
/// than a step then.
const MOST_CUT: f32 = STEP / 4.0;

/// In pixels: what is so close to a whole one may be rounded to either side of it.
const ROUNDED: f32 = 0.05;

/// What is drawn of one node of a thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in super::super) struct Ink {
    pub content: Content,
    /// By so much its shadow leaves it.
    pub beyond: f32,
    /// If it is the thing itself, and painted in all its place: no less is drawn of it, and
    /// this far around it.
    pub framed: Option<f32>,
}

/// One node of a thing.
pub(in super::super) struct Part {
    place: ElementRef,
    ink: Ink,
}

/// Where all there is of a thing is laid out.
#[derive(Clone, Copy, Debug)]
pub(super) struct Extent {
    /// Its left and its upper side, its right and its lower: nothing of it is beyond.
    pub sides: [f32; 4],
    /// So wide and high it is at least, without the smooth edge. Nothing of what is not
    /// painted itself: what lies in it can be smaller than it was reckoned.
    pub least: (f32, f32),
}

impl Part {
    pub fn new(place: ElementRef, ink: Ink) -> Arc<Self> {
        Arc::new(Self { place, ink })
    }

    fn extent(&self) -> Extent {
        let (x, y, width, height) = self.place.rect();
        let (wide, high) = self.ink.content.sides((width, height));
        let beyond = self.ink.beyond + EDGE;
        let (across, down) = (wide - width + beyond, high - height + beyond);
        Extent {
            sides: [x - across, y - down, x + width + across, y + height + down],
            least: self.ink.framed.map_or((0.0, 0.0), |beyond| {
                (width + 2.0 * beyond, height + 2.0 * beyond)
            }),
        }
    }
}

/// The nodes of each thing of a page, for as long as the window has them.
#[derive(Default)]
pub(super) struct Parts(Mutex<HashMap<Arc<str>, Vec<Weak<Part>>>>);

impl Parts {
    pub fn adds(&self, thing: &Arc<str>, part: &Arc<Part>) {
        let mut all = locked(&self.0);
        let parts = all.entry(Arc::clone(thing)).or_default();
        parts.retain(|part| part.strong_count() > 0);
        parts.push(Arc::downgrade(part));
    }

    pub fn keeps(&self, is_there: impl Fn(&str) -> bool) {
        locked(&self.0).retain(|thing, _| is_there(thing));
    }

    /// `None` before it was laid out.
    pub fn extent_of(&self, thing: &str) -> Option<Extent> {
        let all = locked(&self.0);
        let parts = all.get(thing)?.iter().filter_map(Weak::upgrade);
        let parts = parts.filter(|part| part.place.is_attached());
        parts.map(|part| part.extent()).reduce(Extent::with)
    }
}

impl Extent {
    fn with(self, other: Self) -> Self {
        let (one, its) = (self.sides, other.sides);
        Self {
            sides: [
                one[0].min(its[0]),
                one[1].min(its[1]),
                one[2].max(its[2]),
                one[3].max(its[3]),
            ],
            least: (
                self.least.0.max(other.least.0),
                self.least.1.max(other.least.1),
            ),
        }
    }

    pub fn size(&self) -> (f32, f32) {
        let [left, top, right, bottom] = self.sides;
        (right - left, bottom - top)
    }
}

/// What the page is drawn on, in pixels of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in super::super) struct Screen {
    /// Of the window. No picture is larger than that.
    pub width: f32,
    pub height: f32,
    /// How many there are for one of the page.
    pub density: f32,
}

impl Screen {
    /// Before the page was laid out.
    pub const UNKNOWN: Self = Self {
        width: f32::INFINITY,
        height: f32::INFINITY,
        density: 1.0,
    };
}

/// What is laid out so wide and so high, and how it gets to the screen.
#[derive(Clone, Copy, Debug)]
pub(super) struct Laid {
    pub size: (f32, f32),
    /// No less of it is painted.
    pub least: (f32, f32),
    /// How many pixels of the screen one of its scene has.
    pub scale: f32,
    pub screen: Screen,
}

impl Laid {
    /// How much of each of its sides is cut, in pixels of the screen, if it gets so far
    /// `beyond` what cuts it: nothing, or a part of its smooth edge where it is as wide or
    /// high as that itself. `None` if it is more: then it has another size elsewhere, and the
    /// toolkit keeps a picture of each. So one is as large as all of it, or it has none.
    pub fn is_cut_by(&self, way: &Way, beyond: [f32; 4]) -> Option<f32> {
        let [left, top, right, bottom] = beyond;
        if !way.stands() {
            let is_within = beyond.iter().all(|side| *side <= -BESIDE);
            return is_within.then_some(0.0);
        }
        let edge = EDGE * way.to.scale * self.scale / self.screen.density;
        let cut = |before: f32, after: f32| {
            let (least, most) = (before.min(after), before.max(after));
            let is_as_wide = least > 0.0 && most <= edge.min(MOST_CUT);
            (most <= ROUNDED || is_as_wide).then_some(most.max(0.0))
        };
        let most = cut(left, right)?.max(cut(top, bottom)?);
        Some(most * self.screen.density)
    }

    /// What the pictures take that it has there, of which so much is `cut` at each side.
    ///
    /// What lies between two pixels covers one more, and that can need the next larger
    /// picture. The toolkit keeps both, so what has two such sizes counts with both, also
    /// where it stands: it had the other if it came from elsewhere, or is scrolled.
    pub fn bytes(&self, at: Pose, cut: f32) -> usize {
        let (sin, cos) = at.degrees.to_radians().sin_cos();
        let (sin, cos) = (sin.abs(), cos.abs());
        let pixels = |(width, height): (f32, f32)| {
            [width * cos + height * sin, width * sin + height * cos]
                .map(|length| length * at.scale * self.scale)
        };
        // The edge is as wide on every screen, and was reckoned as what the page says.
        let edge = 2.0 * EDGE / self.screen.density;
        let all = |length: f32| length - 2.0 * EDGE + edge;
        let most = pixels((all(self.size.0), all(self.size.1)));
        let least = pixels((self.least.0 + edge, self.least.1 + edge));
        let screen = [self.screen.width, self.screen.height];
        let sides = [0, 1].map(|axis| {
            let steps = |pixels: f32| (pixels.ceil().min(screen[axis]) / STEP).ceil().max(1.0);
            let (small, large) = (
                steps(least[axis] - 2.0 * cut - ROUNDED),
                steps(most[axis] + 1.0 + ROUNDED),
            );
            let has_two = small < large;
            let both = if has_two { 2.0 * large - 1.0 } else { large };
            STEP * both.max(steps(most[axis] + 2.0 * BESIDE * self.screen.density))
        });
        (sides[0] * sides[1] * BYTES_OF_PIXEL) as usize
    }

    /// Whether its picture is the smallest there is wherever it is on its way, however
    /// it grows and turns.
    pub fn is_small(&self, way: &Way) -> bool {
        let across = self.size.0.hypot(self.size.1);
        self.pixels(across, way.from.scale.max(way.to.scale)) <= STEP
    }

    fn pixels(&self, length: f32, scale: f32) -> f32 {
        length * scale * self.scale + 2.0 * BESIDE * self.screen.density
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Pose = Pose {
        x: 0.0,
        y: 0.0,
        degrees: 0.0,
        scale: 1.0,
    };

    fn laid(width: f32, height: f32, scale: f32) -> Laid {
        Laid {
            size: (width, height),
            least: (width - 2.0 * EDGE, height - 2.0 * EDGE),
            scale,
            screen: Screen {
                width: 1_000.0,
                height: 700.0,
                density: 1.0,
            },
        }
    }

    #[test]
    fn what_is_turned_is_reckoned_as_it_stands() {
        let turned = |degrees| Pose { degrees, ..AT };
        let card = laid(300.0, 400.0, 1.0);
        assert_eq!(card.bytes(AT, 0.0), 320 * 448 * 4);
        assert_eq!(card.bytes(turned(90.0), 0.0), 448 * 320 * 4);
        // 212 and 283 of either side, and 16 beside them.
        assert_eq!(card.bytes(turned(45.0), 0.0), 512 * 512 * 4);
    }

    #[test]
    fn what_is_larger_is_reckoned_so_and_no_larger_than_the_window() {
        let half = Pose { scale: 0.5, ..AT };
        let square = laid(100.0, 100.0, 3.0);
        assert_eq!(square.bytes(AT, 0.0), 320 * 320 * 4);
        assert_eq!(square.bytes(half, 0.0), 192 * 192 * 4);
        let list = laid(300.0, 80_000.0, 1.0);
        assert_eq!(list.bytes(AT, 0.0), 320 * 704 * 4);
    }

    #[test]
    fn only_what_stays_in_the_smallest_picture_may_grow_and_turn_with_one() {
        let way = Way {
            from: Pose { scale: 0.0, ..AT },
            ..Way::standing(Pose {
                degrees: 90.0,
                ..AT
            })
        };
        assert!(laid(30.0, 30.0, 1.0).is_small(&way));
        assert!(!laid(30.0, 30.0, 2.0).is_small(&way));
        assert!(!laid(40.0, 30.0, 1.0).is_small(&way));
    }

    #[test]
    fn what_is_close_to_a_step_counts_with_both_sizes_it_can_have() {
        // With the smooth edge it was reckoned with it is a step wide, and a pixel more
        // where it lies between two.
        let close = |width| laid(width, 100.0, 1.0).bytes(AT, 0.0);
        assert_eq!(close(190.9), 256 * 128 * 4);
        assert_eq!(close(191.5), (256 + 192) * 128 * 4);
        assert_eq!(close(192.0), (256 + 192) * 128 * 4);
        assert_eq!(close(192.1), 256 * 128 * 4);
        let both = laid(192.0, 192.0, 1.0);
        assert_eq!(both.bytes(AT, 0.0), (256 + 192) * (256 + 192) * 4);
        // Nobody knows how large it is but that it is no larger.
        let unpainted = Laid {
            least: (0.0, 0.0),
            ..laid(150.0, 100.0, 1.0)
        };
        assert_eq!(unpainted.bytes(AT, 0.0), (192 + 128) * (128 + 64) * 4);
        // Without the edge it is a step less.
        let flush = laid(194.0, 100.0, 1.0);
        assert_eq!(flush.bytes(AT, 0.0), 256 * 128 * 4);
        assert_eq!(flush.bytes(AT, 1.0), (256 + 192) * 128 * 4);
    }

    #[test]
    fn what_is_cut_has_no_picture_but_for_its_smooth_edge() {
        let (one, twice) = (laid(100.0, 100.0, 1.0), laid(100.0, 100.0, 2.0));
        let stands = Way::standing(AT);
        assert_eq!(one.is_cut_by(&stands, [-1.0; 4]), Some(0.0));
        assert_eq!(one.is_cut_by(&stands, [2.0; 4]), Some(2.0));
        assert_eq!(one.is_cut_by(&stands, [2.5; 4]), None);
        assert_eq!(twice.is_cut_by(&stands, [4.0; 4]), Some(4.0));
        // As wide as what cuts it, or only at one edge of that.
        assert_eq!(one.is_cut_by(&stands, [2.0, -9.0, 1.0, -9.0]), Some(2.0));
        assert_eq!(one.is_cut_by(&stands, [2.0, -9.0, -1.0, -9.0]), None);
        let goes = Way {
            from: Pose { x: 9.0, ..AT },
            ..stands
        };
        assert_eq!(one.is_cut_by(&goes, [-8.0, -7.0, -8.0, -8.0]), None);
        assert_eq!(one.is_cut_by(&goes, [-8.0; 4]), Some(0.0));
    }
}
