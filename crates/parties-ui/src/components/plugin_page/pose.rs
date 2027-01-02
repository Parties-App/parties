//! Where a thing is in its scene, and how it gets from there to another place.
//!
//! The toolkit takes a transform apart to go from one to the next, and then
//! knows a turn only between half a turn one way and half a turn the other. So
//! a thing lies in two boxes, one in the other, and each has half of its turn:
//! together they turn it as far as the numbers of the page say, up to a whole
//! turn either way. What is beyond that is what is left of it.

use std::time::{Duration, Instant};

use lurq::{animation::Easing, node::transform::Transform2D};
use parties_plugin_api::page::{Curve, Motion, Node, Placement, Size};

use crate::theme::motion::easing;

/// The place, the turn and the size of a thing. Its middle is at `x` and `y` from
/// the middle of its scene, where one without a place is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Pose {
    pub x: f32,
    pub y: f32,
    pub degrees: f32,
    pub scale: f32,
}

/// Further than this it has no turn of its own.
const WHOLE: f32 = 360.0;
/// Half a turn is the same to either side, and the toolkit would take the wrong
/// one: as much less tells it which, and nobody sees it.
const HALF: f32 = WHOLE / 2.0 * (1.0 - 1e-5);

impl Pose {
    /// Where the page has `node`, which lies directly in a scene of this size.
    pub fn of(node: &Node, scene: Size) -> Self {
        Self::at(node.style.place, scene)
    }

    /// Where it comes from, which is its place if its entrance has none.
    pub fn before(node: &Node, scene: Size) -> Self {
        let entrance = node.style.entrance.and_then(|entrance| entrance.place);
        Self::at(entrance.or(node.style.place), scene)
    }

    fn at(place: Option<Placement>, scene: Size) -> Self {
        let Some(place) = place else {
            return Self {
                scale: 1.0,
                ..Self::default()
            };
        };
        let degrees = if place.degrees.abs() > WHOLE {
            place.degrees % WHOLE
        } else {
            place.degrees
        };
        Self {
            x: place.x - scene.width / 2.0,
            y: place.y - scene.height / 2.0,
            degrees,
            scale: place.scale,
        }
    }

    /// Where in the scene a point of it is, from the middle of either.
    pub fn in_scene(self, (x, y): (f32, f32)) -> (f32, f32) {
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        let (x, y) = (x * self.scale, y * self.scale);
        (x * cos - y * sin + self.x, x * sin + y * cos + self.y)
    }

    /// The other way. `None` in something that has no size.
    pub fn of_thing(self, (x, y): (f32, f32)) -> Option<(f32, f32)> {
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        let (x, y) = (x - self.x, y - self.y);
        let turned = (x * cos + y * sin, y * cos - x * sin);
        let scale = self.scale;
        (scale > 0.0).then(|| (turned.0 / scale, turned.1 / scale))
    }

    /// What the outer and the inner box are drawn with. Nothing is drawn smaller than
    /// `least`: what has no size at all has no way back, and the toolkit would not go
    /// to it.
    pub fn boxes(self, least: f32) -> [Transform2D; 2] {
        let half = (self.degrees / 2.0).clamp(-HALF, HALF);
        let half = Transform2D::rotate_deg(half);
        [
            Transform2D::translate(self.x, self.y).then(&half),
            half.then(&Transform2D::scale_uniform(self.scale.max(least))),
        ]
    }
}

/// From where something in a scene goes to where, or stands.
#[derive(Clone, Copy, Debug)]
pub(super) struct Way {
    pub from: Pose,
    pub to: Pose,
    /// By this part of all its way it goes too far before it comes back.
    pub past: f32,
}

/// [`Curve::Settle`] does so by a little less.
const PAST: f32 = 0.06;

impl Way {
    pub const fn standing(at: Pose) -> Self {
        Self {
            from: at,
            to: at,
            past: 0.0,
        }
    }

    pub fn stands(&self) -> bool {
        self.from == self.to
    }

    /// Whether it is as large and turned as far all the way.
    pub fn is_even(&self) -> bool {
        (self.from.scale, self.from.degrees) == (self.to.scale, self.to.degrees)
    }

    /// Between these it is all the time.
    pub fn ends(&self) -> [Pose; 3] {
        let past = |from: f32, to: f32| to + (to - from) * self.past;
        let furthest = Pose {
            x: past(self.from.x, self.to.x),
            y: past(self.from.y, self.to.y),
            ..self.to
        };
        [self.from, self.to, furthest]
    }
}

/// How something goes from one value to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Flight<T> {
    pub from: T,
    pub since: Instant,
    pub motion: Motion,
}

impl<T> Flight<T> {
    /// When it leaves where it came from.
    pub fn sets_off(&self) -> Instant {
        self.since + delay(&self.motion)
    }

    pub fn is_over(&self, now: Instant) -> bool {
        self.ends() <= now
    }

    pub fn ends(&self) -> Instant {
        self.sets_off() + duration(&self.motion)
    }

    /// How much of its time has passed, from 0 to 1.
    fn passed(&self, now: Instant) -> f64 {
        let gone = now.saturating_duration_since(self.sets_off());
        let all = duration(&self.motion);
        if all.is_zero() {
            return if self.is_over(now) { 1.0 } else { 0.0 };
        }
        (gone.as_secs_f64() / all.as_secs_f64()).min(1.0)
    }
}

/// By so much later than it is something is found to be seen or not.
const SOON: Duration = Duration::from_micros(250);

impl Flight<Pose> {
    pub fn way(&self, to: Pose) -> Way {
        let past = match self.motion.curve {
            Curve::Settle => PAST,
            Curve::Linear | Curve::Smooth => 0.0,
        };
        Way {
            from: self.from,
            to,
            past,
        }
    }

    /// When it gets as large as `scale` on its way to `to`, or smaller than that.
    /// `None` if it is so all the way, or is not.
    pub fn crosses(&self, to: Pose, scale: f32) -> Option<Instant> {
        let is_small = |pose: Pose| pose.scale < scale;
        let is_small_then = is_small(to);
        if is_small(self.from) == is_small_then {
            return None;
        }
        let (mut before, mut after) = (self.sets_off(), self.ends());
        while after.saturating_duration_since(before) > SOON {
            let middle = before + after.saturating_duration_since(before) / 2;
            if is_small(self.at(to, middle)) == is_small_then {
                after = middle;
            } else {
                before = middle;
            }
        }
        Some(after)
    }

    /// Where it is now on its way to `to`.
    pub fn at(&self, to: Pose, now: Instant) -> Pose {
        let passed = self.passed(now);
        let [outer, inner] = boxes_ease(self.motion.curve).map(|way| way.evaluate(passed) as f32);
        let from = self.from;
        let between = |from: f32, to: f32, part: f32| from + (to - from) * part;
        Pose {
            x: between(from.x, to.x, outer),
            y: between(from.y, to.y, outer),
            degrees: between(from.degrees, to.degrees, (outer + inner) / 2.0),
            scale: between(from.scale, to.scale, inner),
        }
    }
}

pub(super) fn duration(motion: &Motion) -> Duration {
    Duration::from_millis(motion.ms.into())
}

pub(super) fn delay(motion: &Motion) -> Duration {
    Duration::from_millis(motion.delay_ms.into())
}

/// How the outer and the inner box go. What goes too far and comes back does so
/// with its place and not with its size: on the way to nothing it would come out
/// on the other side, as in a mirror.
pub(super) const fn boxes_ease(curve: Curve) -> [Easing; 2] {
    match curve {
        Curve::Linear => [Easing::Linear, Easing::Linear],
        Curve::Smooth => [easing::STANDARD, easing::STANDARD],
        Curve::Settle => [easing::SETTLE, easing::SPRING],
    }
}

impl Flight<f32> {
    /// How much of it is seen now, on the way to `to`.
    pub fn at(&self, to: f32, now: Instant) -> f32 {
        let part = fade_ease(self.motion.curve).evaluate(self.passed(now)) as f32;
        self.from + (to - self.from) * part
    }
}

/// How what is seen of it goes: never further than all of it.
pub(super) const fn fade_ease(curve: Curve) -> Easing {
    boxes_ease(curve)[1]
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURVES: [Curve; 3] = [Curve::Linear, Curve::Smooth, Curve::Settle];

    fn flight(from: f32, curve: Curve) -> Flight<Pose> {
        Flight {
            from: of_size(from),
            since: Instant::now(),
            motion: Motion {
                ms: 1_000,
                delay_ms: 500,
                curve,
            },
        }
    }

    fn of_size(scale: f32) -> Pose {
        Pose {
            x: scale * 100.0,
            scale,
            ..Pose::default()
        }
    }

    #[test]
    fn it_is_never_further_than_its_way_says() {
        for curve in CURVES {
            let flight = flight(0.0, curve);
            let to = of_size(1.0);
            let furthest = flight.way(to).ends()[2].x;
            let is_at = |ms| flight.at(to, flight.since + Duration::from_millis(ms)).x;
            let most = (0..1_600).map(is_at).fold(0.0, f32::max);
            assert!(most <= furthest, "{curve:?}: {most}");
            // And not much less.
            assert!(most > furthest - 2.0, "{curve:?}: {most}");
        }
    }

    #[test]
    fn when_it_is_seen_first_and_last_is_known_before() {
        for curve in CURVES {
            for (from, to) in [(0.0, 1.0), (1.0, 0.0), (0.001, 3.0)] {
                let (flight, to) = (flight(from, curve), of_size(to));
                let at = flight.crosses(to, 0.002).expect("it does");
                let is_seen = |at| flight.at(to, at).scale >= 0.002;
                let before = at - 2 * SOON;
                assert_eq!(is_seen(at), to.scale > 0.0, "{curve:?} {from}");
                assert_eq!(is_seen(before), from > 0.5, "{curve:?} {from}");
            }
        }
        let flight = flight(1.0, Curve::Linear);
        assert_eq!(flight.crosses(of_size(2.0), 0.002), None);
    }
}
