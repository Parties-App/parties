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

use super::super::{board::locked, pose::Pose};

/// A picture is made for so many pixels of the screen and the multiples of it.
const STEP: f32 = 64.0;
/// What is drawn beside a node in pixels of the window that the page does not ask for:
/// the ring of the keyboard, and letters that lean out of their line.
const BESIDE: f32 = 8.0;
const BYTES_OF_PIXEL: f32 = 4.0;

/// One node of a thing.
pub(in super::super) struct Part {
    place: ElementRef,
    /// By so much its shadow leaves it.
    beyond: f32,
}

impl Part {
    pub fn new(place: ElementRef, beyond: f32) -> Arc<Self> {
        Arc::new(Self { place, beyond })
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

    /// How wide and how high it is with all its parts, where it is laid out. `None`
    /// before it was.
    pub fn size_of(&self, thing: &str) -> Option<(f32, f32)> {
        let all = locked(&self.0);
        let parts = all.get(thing)?.iter().filter_map(Weak::upgrade);
        let parts = parts.filter(|part| part.place.is_attached());
        let sides = parts.map(|part| {
            let (x, y, width, height) = part.place.rect();
            let out = part.beyond;
            [x - out, y - out, x + width + out, y + height + out]
        });
        let all = sides.reduce(|one, other| {
            [
                one[0].min(other[0]),
                one[1].min(other[1]),
                one[2].max(other[2]),
                one[3].max(other[3]),
            ]
        });
        all.map(|[left, top, right, bottom]| (right - left, bottom - top))
    }
}

/// What a picture takes of something so large that goes from one place to another or
/// stands there. `scale` is how many pixels of the screen one of its scene has, and
/// `density` how many one of the window has.
pub(super) fn bytes(
    (width, height): (f32, f32),
    [from, to]: [Pose; 2],
    (scale, density): (f32, f32),
) -> usize {
    let (wide, high) = if from.degrees == to.degrees {
        let (sin, cos) = to.degrees.to_radians().sin_cos();
        let (sin, cos) = (sin.abs(), cos.abs());
        (width * cos + height * sin, width * sin + height * cos)
    } else {
        // It is no wider than this however it is turned.
        let most = width.hypot(height);
        (most, most)
    };
    let scale = scale * from.scale.max(to.scale);
    let side = |length: f32| {
        let pixels = length * scale + 2.0 * BESIDE * density;
        (pixels / STEP).ceil() * STEP
    };
    (side(wide) * side(high) * BYTES_OF_PIXEL) as usize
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

    #[test]
    fn what_turns_is_reckoned_as_wide_as_it_gets_and_what_stands_as_it_stands() {
        let turned = |degrees| Pose { degrees, ..AT };
        let card = (300.0, 400.0);
        let at = |poses| bytes(card, poses, (1.0, 1.0));
        assert_eq!(at([AT, AT]), 320 * 448 * 4);
        assert_eq!(at([turned(90.0), turned(90.0)]), 448 * 320 * 4);
        // 500 from corner to corner.
        assert_eq!(at([AT, turned(90.0)]), 576 * 576 * 4);
    }

    #[test]
    fn what_grows_is_reckoned_as_large_as_it_gets() {
        let half = Pose { scale: 0.5, ..AT };
        let at = |poses| bytes((100.0, 100.0), poses, (3.0, 2.0));
        assert_eq!(at([half, AT]), at([AT, AT]));
        assert_eq!(at([AT, half]), at([AT, AT]));
        assert_eq!(at([AT, AT]), 384 * 384 * 4);
        assert_eq!(at([half, half]), 192 * 192 * 4);
    }
}
