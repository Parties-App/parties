//! What goes by the time of the party: clocks, and how far something is, as a bar
//! or as a ring around something.

use std::f32::consts::PI;

use lurq::{
    components::{Rect, Stack},
    layout::{StackAlignment, layout_kind::SizeBounds},
    node::{Element as Built, border::Border, color::Color, dimension::Dimension},
};
use parties_plugin_api::page::{Clock, Progress};

use super::{
    holders::padding,
    look::{Dressed, ink_of, role},
    moving::{Now, moves, seconds_of, share_of, written},
    node::{Drawing, NodeView},
    place::{Placed, Side},
};
use crate::{
    components::{
        control::{Role as Is, Said},
        surface::FILL,
    },
    theme::typography::figures,
};

/// Rounds the ends of anything that is as low as a bar.
const ROUND: f32 = 999.0;
/// How wide and high a ring is whose node does not say so, with nothing around
/// which it could lie.
const RING: f32 = 40.0;
/// The line of a ring is this part of how wide that is, and [`LINE`] at least: 3
/// around the picture of a member of 64.
const PART: f32 = 1.0 / 26.0;
const LINE: f32 = 2.0;

pub(super) fn clock(of: &Drawing<'_>, clock: &Clock) -> Built {
    let party_ms = of.board.now_ms();
    let now = party_ms.map(|now| seconds_of(clock, now));
    let until = now.and_then(|now| now.until_ms);
    of.board.board().beats.moves(of.key, party_ms, until);
    // Nothing is shown of a time that is not known.
    let time = now.map(|now| written(now.is)).unwrap_or_default();
    let ink = ink_of(&of.paint, &of.node.style, clock.role);
    figures(of.letters.line(role(clock.role), ink, &time))
        .padding_custom(padding(&of.node.style))
        .sized(of.sides)
        .dressed(&of.look)
        .into()
}

pub(super) fn bar(view: &NodeView, of: &Drawing<'_>, progress: &Progress) -> Built {
    let length = view.pixel_size(of).map_or(0, |(width, _)| width) as f32;
    let share = share(of, progress, length);
    let ink = of.paint.ink(&of.node.style, of.paint.accent);
    let track = Stack::new()
        .ref_element(view.place())
        .background(of.paint.switch_track)
        .rounded(ROUND)
        .clip()
        .sized(of.sides)
        .dressed(&of.look);
    let full = Rect::new(Dimension::Pct(share * 100.0), FILL);
    let full = full.background(ink).rounded(ROUND);
    // How far it is says nothing of how much room the bar takes.
    let all = told(track, of).child(full.drop_outside(SizeBounds::new()));
    all.into()
}

/// It begins at the top and goes round as a clock does. It is the line around
/// something round, of which one dash is seen: nothing is painted for it, and it is
/// as sharp in a scene that is drawn larger.
pub(super) fn ring(view: &NodeView, of: &Drawing<'_>, progress: &Progress) -> Built {
    let sides = of.sides.otherwise_wide(RING).otherwise_high(RING);
    let side = match (sides.width, sides.height) {
        (Side::Pixels(width), Side::Pixels(height)) => width.min(height),
        _ => view
            .laid_out()
            .map_or(0.0, |(width, height)| width.min(height)),
    };
    let line = (side * PART).max(LINE).min(side / 2.0);
    let around = PI * (side - line);
    let of_screen = of.pixels(around);
    let share = share(of, progress, of_screen);
    let circle = |color: Color| {
        Stack::new()
            .size(side, side)
            .rounded(side / 2.0)
            .border(Border::inside(line, color))
    };
    let ink = of.paint.ink(&of.node.style, of.paint.accent);
    let lit = Border::inside(line, ink);
    let lit = match share {
        // Not a whole pixel of it: a dash of no length is a line without any.
        share if share * of_screen < 1.0 => None,
        share if share >= 1.0 => Some(lit),
        share => Some(lit.dash(share * around, (1.0 - share) * around)),
    };
    let lit = lit.map(|lit| circle(ink).border(lit));
    let rings = (side > 0.0).then(|| circle(of.paint.switch_track));
    let all = Stack::new()
        .ref_element(view.place())
        .stack_align(StackAlignment::Center)
        .overflow_visible()
        // What it is around is pressed through it.
        .pointer_events_none()
        .sized(sides)
        .dressed(&of.look)
        .with_children(
            rings
                .into_iter()
                .chain(lit)
                .map(|ring| ring.drop_outside(SizeBounds::new())),
        );
    told(all, of).into()
}

/// How far it is, and when that is another pixel of the `length` it has on the
/// screen.
fn share(of: &Drawing<'_>, progress: &Progress, length: f32) -> f32 {
    let time = of.board.now_ms();
    let now: Option<Now<f32>> = share_of(&progress.value, time, length);
    let beats = &of.board.board().beats;
    if moves(&progress.value) {
        beats.moves(of.key, time, now.and_then(|now| now.until_ms));
    } else {
        beats.stays(of.key);
    }
    now.map_or(0.0, |now| now.is)
}

fn told(place: Stack, of: &Drawing<'_>) -> Stack {
    // An empty name says that nothing is read of it.
    let called = match of.node.name {
        Some(_) => of.seen.name(),
        None => Some(of.seen.text()),
    };
    match called {
        Some(called) => place.role(Is::Status).called(called),
        None => place,
    }
}
