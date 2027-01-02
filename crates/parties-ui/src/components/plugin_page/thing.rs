//! What lies directly in a scene, at the place the page gives it, or on its way
//! there ([`super::flights`]).

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use lurq::{
    animation::{Easing, Transition},
    components::Stack,
    core::ElementRef,
    node::{Element as Built, HitTestBehavior, transform::Transform2D},
};
use parties_plugin_api::page::{Motion, Node};

use super::{
    flights::Course,
    pose::{boxes_ease, delay, duration, fade_ease},
    scene::{Inside, Stage, Zoom},
};

/// By so much it lies elsewhere in its scene, for the toolkit to take the place it is
/// on its way to for another one. Nobody sees it. It is the same however large the
/// scene is drawn, as is all there is of its place: with another size of the window
/// what is on its way would set off anew.
const ELSEWHERE: f32 = 0.02;

/// What the inside of the thing `node` knows of it.
pub(super) fn inside(
    (stage, zoom): (&Arc<Stage>, Zoom),
    (key, node, place): (&Arc<str>, &Node, &ElementRef),
    (course, now): (&Course, Instant),
) -> Inside {
    let scale = node.style.place.map_or(1.0, |place| place.scale);
    let size = (scale, course.is_growing(now));
    let seen = (course.pale(now), node.style.opacity > 0.0);
    Inside::of((stage, zoom), (key, place), size, seen)
}

/// `built` where the thing has it. What is `gone` takes no press.
pub(super) fn placed(built: Built, course: &Course, inside: &Inside, gone: bool) -> Built {
    let [outer, inner] = course.to.boxes(course.least);
    let elsewhere = if course.turned { ELSEWHERE } else { 0.0 };
    let [moves, fades] = course.motions();
    let [outer_ease, inner_ease] =
        [0, 1].map(|at| move |motion: Motion| boxes_ease(motion.curve)[at]);
    let moved = |mut to: Transform2D| {
        to.tx += elsewhere;
        to
    };
    let inner = Stack::new()
        .overflow_visible()
        .hit_test(HitTestBehavior::ContentOnly)
        .transform(moved(inner))
        .transition(goes(Transition::transform(), moves, inner_ease))
        .child(built);
    let outer = Stack::new()
        .ref_element(inside.thing.1.clone())
        .overflow_visible()
        .hit_test(if gone {
            HitTestBehavior::None
        } else {
            HitTestBehavior::ContentOnly
        })
        .transform(moved(outer))
        .transition(goes(Transition::transform(), moves, outer_ease))
        .opacity(course.opacity())
        .transition(goes(Transition::opacity(), fades, |motion| {
            fade_ease(motion.curve)
        }));
    outer.child(inner).into()
}

/// As `motion` says, and at once without one.
fn goes(way: Transition, motion: Option<Motion>, ease: impl Fn(Motion) -> Easing) -> Transition {
    match motion {
        Some(motion) => way
            .duration(duration(&motion))
            .delay(delay(&motion))
            .easing(ease(motion)),
        None => way.duration(Duration::ZERO),
    }
}
