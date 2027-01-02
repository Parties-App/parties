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

/// One node of a thing.
pub(in super::super) struct Part {
    place: ElementRef,
    /// By so much its shadow leaves it.
    beyond: f32,
    content: Content,
}

impl Part {
    pub fn new(place: ElementRef, beyond: f32, content: Content) -> Arc<Self> {
        Arc::new(Self {
            place,
            beyond,
            content,
        })
    }

    /// Its left and its upper side, its right and its lower, with all that is drawn of
    /// it.
    fn sides(&self) -> [f32; 4] {
        let (x, y, width, height) = self.place.rect();
        let (wide, high) = self.content.sides((width, height));
        let beyond = self.beyond + EDGE;
        let (across, down) = (wide - width + beyond, high - height + beyond);
        [x - across, y - down, x + width + across, y + height + down]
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

    /// Where all there is of it is laid out: its left and its upper side, its right and
    /// its lower. `None` before it was.
    pub fn sides_of(&self, thing: &str) -> Option<[f32; 4]> {
        let all = locked(&self.0);
        let parts = all.get(thing)?.iter().filter_map(Weak::upgrade);
        let parts = parts.filter(|part| part.place.is_attached());
        parts.map(|part| part.sides()).reduce(|one, other| {
            [
                one[0].min(other[0]),
                one[1].min(other[1]),
                one[2].max(other[2]),
                one[3].max(other[3]),
            ]
        })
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
    /// How many pixels of the screen one of its scene has.
    pub scale: f32,
    pub screen: Screen,
}

impl Laid {
    /// What a picture takes of it there.
    pub fn bytes(&self, at: Pose) -> usize {
        let (width, height) = self.size;
        let (sin, cos) = at.degrees.to_radians().sin_cos();
        let (sin, cos) = (sin.abs(), cos.abs());
        let (wide, high) = (width * cos + height * sin, width * sin + height * cos);
        let side = |length: f32, most: f32| {
            let pixels = self.pixels(length, at.scale).min(most);
            (pixels / STEP).ceil() * STEP
        };
        let all = side(wide, self.screen.width) * side(high, self.screen.height);
        (all * BYTES_OF_PIXEL) as usize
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
        assert_eq!(card.bytes(AT), 320 * 448 * 4);
        assert_eq!(card.bytes(turned(90.0)), 448 * 320 * 4);
        // 212 and 283 of either side, and 16 beside them.
        assert_eq!(card.bytes(turned(45.0)), 512 * 512 * 4);
    }

    #[test]
    fn what_is_larger_is_reckoned_so_and_no_larger_than_the_window() {
        let half = Pose { scale: 0.5, ..AT };
        let square = laid(100.0, 100.0, 3.0);
        assert_eq!(square.bytes(AT), 320 * 320 * 4);
        assert_eq!(square.bytes(half), 192 * 192 * 4);
        let list = laid(300.0, 80_000.0, 1.0);
        assert_eq!(list.bytes(AT), 320 * 704 * 4);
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
}
