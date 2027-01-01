//! What lies directly in a scene, at the place the page gives it, or on its way
//! there ([`super::flights`]).

use std::{sync::Arc, time::Duration};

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
    scene::{Inside, LEAST_SCALE, Stage, Zoom},
};

/// By so much it lies elsewhere in its scene, for the toolkit to take the place it is
/// on its way to for another one. Nobody sees it. It is the same however large the
/// scene is drawn, as is all there is of its place: with another size of the window
/// what is on its way would set off anew.
const ELSEWHERE: f32 = 0.02;
/// So much less is seen of what was stopped while it was fading, for the same reason:
/// or so much more, of what nothing was to be seen of.
const STOPPED: f32 = 0.000_1;

/// What the inside of the thing `node` knows of it.
pub(super) fn inside(
    (stage, zoom): (&Arc<Stage>, Zoom),
    (key, node, place): (&Arc<str>, &Node, &ElementRef),
    course: &Course,
) -> Inside {
    let scale = node.style.place.map_or(1.0, |place| place.scale);
    let own = node.style.opacity;
    let pale = if course.has_layer { 1.0 } else { own };
    Inside::of((stage, zoom), (key, place), scale, (pale, own > 0.0))
}

/// `built` where the thing has it.
pub(super) fn placed(built: Built, course: &Course, inside: &Inside, zoom: Zoom) -> Built {
    let [outer, inner] = course.to.boxes();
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
    let seen = if course.has_layer { course.seen } else { 1.0 };
    let seen = if course.is_stopped {
        (seen - STOPPED).abs()
    } else {
        seen
    };
    let is_nothing = course.to.scale * zoom.most < LEAST_SCALE;
    let outer = Stack::new()
        .ref_element(inside.thing.1.clone())
        .overflow_visible()
        .hit_test(if is_nothing {
            HitTestBehavior::None
        } else {
            HitTestBehavior::ContentOnly
        })
        .transform(moved(outer))
        .transition(goes(Transition::transform(), moves, outer_ease))
        .opacity(seen)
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
