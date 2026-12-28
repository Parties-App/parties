//! Where the window of a popped-out stream opens while others are open: on none
//! of them, for as long as there is room.
//!
//! It is searched for near the place the window would have alone
//! ([`PopOutPlace::beside`]): straight above that, then in a column to the left
//! of it, then anywhere else. When nothing is free it lies a step down and to
//! the right of the one that opened last. All of it is in physical pixels, and
//! computed in `i64`: a screen may lie far to the left of the main one.

use super::{PopOutPlace, Proportions};

/// How many steps of [`PopOutPlace::STEP`] are tried for a place on which no
/// other window lies exactly.
const MOST_STEPS: i64 = 64;

/// What is around a window that opens.
#[derive(Clone, Copy, Debug)]
pub struct Surroundings<'a> {
    /// What the window is to stay within, unless the place it would have alone
    /// is free: the user may have moved it anywhere.
    pub area: PopOutPlace,
    /// The windows of other streams, in the order they were opened.
    pub open: &'a [PopOutPlace],
    /// Between two windows.
    pub gap: u32,
    /// How far down and to the right of the last one it lies when nothing is
    /// free.
    pub step: u32,
}

/// One side of a rectangle: from `start`, `length` long.
#[derive(Clone, Copy)]
struct Span {
    start: i64,
    length: i64,
}

impl Span {
    const fn end(self) -> i64 {
        self.start + self.length
    }

    const fn is_apart_from(self, other: Self, gap: i64) -> bool {
        self.start >= other.end() + gap || other.start >= self.end() + gap
    }

    /// Where something `length` long that is to be within this may start, near
    /// `wanted`: there, at either end, and beside each of `others`. A search
    /// over these misses no free place: a free one can be moved to the start of
    /// this or against another without leaving the free ones.
    fn starts(self, wanted: i64, length: i64, others: impl Iterator<Item = Self>) -> Vec<i64> {
        let last = self.end() - length;
        let mut starts = vec![wanted.min(last).max(self.start), self.start, last];
        starts.extend(others.flat_map(|other| [other.start - length, other.end()]));
        starts.retain(|start| (self.start..=last).contains(start));
        starts
    }

    /// `start` for something `length` long, begun anew from the start of this
    /// where it would leave it.
    fn wrapped(self, start: i64, length: i64) -> i64 {
        let room = self.length - length;
        if room < 0 {
            return start;
        }
        self.start + (start - self.start).rem_euclid(room + 1)
    }
}

impl PopOutPlace {
    /// Between two windows that opened beside each other, in logical pixels.
    pub const GAP: u32 = 12;
    /// How far a window lies from the last one when there is no room beside
    /// them, in logical pixels.
    pub const STEP: u32 = 32;

    fn across(self) -> Span {
        Span {
            start: self.x.into(),
            length: self.width.into(),
        }
    }

    fn down(self) -> Span {
        Span {
            start: self.y.into(),
            length: self.height.into(),
        }
    }

    /// Whether the two do not lie on each other, with at least `gap` between
    /// them.
    fn is_apart_from(self, other: &Self, gap: i64) -> bool {
        self.across().is_apart_from(other.across(), gap)
            || self.down().is_apart_from(other.down(), gap)
    }

    /// The same window with its top left corner at `x`, `y`.
    fn at(self, x: i64, y: i64) -> Self {
        let whole = |at: i64| at.clamp(i32::MIN.into(), i32::MAX.into()) as i32;
        Self {
            x: whole(x),
            y: whole(y),
            ..self
        }
    }

    /// `self` less `inset` on every side: what the windows of streams that open
    /// beside each other stay within.
    #[must_use]
    pub fn inset_by(self, inset: u32) -> Self {
        let less = |length: u32| length.saturating_sub(inset.saturating_mul(2));
        let inside = self.at(
            i64::from(self.x) + i64::from(inset),
            i64::from(self.y) + i64::from(inset),
        );
        Self {
            width: less(self.width),
            height: less(self.height),
            ..inside
        }
    }

    /// What the two both cover; `None` when that is nothing.
    pub(super) fn common_with(self, other: Self) -> Option<Self> {
        let side = |one: Span, other: Span| {
            let start = one.start.max(other.start);
            let length = one.end().min(other.end()) - start;
            let length = u32::try_from(length).ok().filter(|length| *length > 0)?;
            Some((start, length))
        };
        let (x, width) = side(self.across(), other.across())?;
        let (y, height) = side(self.down(), other.down())?;
        Some(
            Self {
                width,
                height,
                ..self
            }
            .at(x, y),
        )
    }

    /// No larger than `area`, in its own proportions. An area without a size
    /// holds nothing and changes nothing.
    pub(super) fn no_larger_than(self, area: Self) -> Self {
        if area.width == 0
            || area.height == 0
            || (self.width <= area.width && self.height <= area.height)
        {
            return self;
        }
        let shape = Proportions::of(self.width, self.height);
        let width = area.width.min(shape.width_for(area.height));
        let height = shape.height_for(width).min(area.height);
        Self {
            width,
            height,
            ..self
        }
    }

    /// Where a window that would be at `self` alone opens, with others `around`
    /// it. Where nothing lies it is `self`.
    #[must_use]
    pub fn beside(self, around: Surroundings<'_>) -> Self {
        if self.is_free_of(around.open) {
            self
        } else {
            self.within(around)
        }
    }

    /// Whether it lies on none of `open`.
    pub(super) fn is_free_of(self, open: &[Self]) -> bool {
        open.iter().all(|other| self.is_apart_from(other, 0))
    }

    /// The free place in the area nearest to `self`, which is taken.
    pub(super) fn within(self, around: Surroundings<'_>) -> Self {
        let Some(last) = around.open.last() else {
            return self;
        };
        let is_free = |place: Self, gap| {
            let mut open = around.open.iter();
            open.all(|other| place.is_apart_from(other, gap))
        };
        let window = self.no_larger_than(around.area);
        // With the gap where it fits, and without it before one lies on
        // another.
        let free = [i64::from(around.gap), 0].into_iter().find_map(|gap| {
            let mut places = window.places_in(around, gap);
            places.retain(|place| is_free(*place, gap));
            places.into_iter().min_by_key(|place| window.rank(*place))
        });
        free.unwrap_or_else(|| window.a_step_from(*last, around))
    }

    /// The places in the area that are worth a look ([`Span::starts`]).
    fn places_in(self, around: Surroundings<'_>, gap: i64) -> Vec<Self> {
        let with_gap = |side: Span| Span {
            start: side.start - gap,
            length: side.length + 2 * gap,
        };
        let open = around.open.iter();
        let across = open.clone().map(|other| with_gap(other.across()));
        let down = open.map(|other| with_gap(other.down()));
        let xs = (around.area.across()).starts(self.x.into(), self.width.into(), across);
        let ys = (around.area.down()).starts(self.y.into(), self.height.into(), down);
        let column = |x: &i64| {
            let x = *x;
            ys.iter().map(move |y| self.at(x, *y)).collect::<Vec<_>>()
        };
        xs.iter().flat_map(column).collect()
    }

    /// Which of two free places a window that would be at `self` takes: the one
    /// with the smaller rank.
    fn rank(self, place: Self) -> (u8, i64, i64) {
        let left = i64::from(self.x) - i64::from(place.x);
        let up = i64::from(self.y) - i64::from(place.y);
        match (left, up) {
            // Straight above it, as near as there is room.
            (0, 1..) => (0, up, 0),
            // The next column to the left, from the bottom.
            (1.., _) => (1, left, -i64::from(place.y)),
            _ => (2, left.abs(), up.abs()),
        }
    }

    /// A step down and to the right of `last`, and as many more as it takes to
    /// lie exactly on no other. Beyond an edge of the area it begins anew at
    /// the opposite one.
    fn a_step_from(self, last: Self, around: Surroundings<'_>) -> Self {
        let place = |steps: i64| {
            let by = steps * i64::from(around.step);
            let x = i64::from(last.x) + by;
            let y = i64::from(last.y) + by;
            self.at(
                around.area.across().wrapped(x, self.width.into()),
                around.area.down().wrapped(y, self.height.into()),
            )
        };
        let covers = |place: &Self| {
            let mut open = around.open.iter();
            open.any(|other| (other.x, other.y) == (place.x, place.y))
        };
        let mut places = (1..=MOST_STEPS).map(place);
        places.find(|it| !covers(it)).unwrap_or_else(|| place(1))
    }
}

#[cfg(test)]
mod tests;
