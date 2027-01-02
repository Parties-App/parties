//! How the builders of the toolkit take a motion: the movements and the
//! transitions of [`motion`](super) as methods of theirs.

use std::time::Duration;

use lurq::{
    animation::Transition,
    components::{Button, Column, Row, ScrollVertical, Slider, Stack},
    node::{Outline, color::Color},
};

use super::{
    Enter, Exit, Motion, clear, dim, duration, easing, fill, glow, ring, state_dim, state_fill,
    state_stroke, stroke,
};
use crate::theme::tokens::Surface;

/// How much a pressed control dims.
const PRESSED_OPACITY: f32 = 0.72;
/// The ring of what the keyboard is on: its width and its distance from the
/// edge. It lies inside: a list, a panel and a dialog cut off what reaches
/// past them.
pub(crate) const FOCUS_RING: (f32, f32) = (2.0, -2.0);
/// How far the ring stands from what has no edge of its own: a message.
const FOCUS_RING_APART: f32 = 4.0;

/// Where the ring is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ring {
    /// Inside of the edge.
    Within,
    /// Around what has none.
    Apart,
}

/// What the builders take from this module. A trait, because lurq's
/// builders share their methods by name only.
pub trait Animated: Sized {
    /// Comes in with `enter`.
    #[must_use]
    fn entering(self, motion: Motion, enter: Enter) -> Self;

    /// Leaves with `exit`. Only an element with an id or a key leaves so,
    /// from a container with [`Self::keeps_leaving`], or as the content of
    /// a popup.
    #[must_use]
    fn leaving(self, motion: Motion, exit: Exit) -> Self;

    /// Grows and shrinks to a new width: at once where motion is reduced.
    #[must_use]
    fn unfolds(self, motion: Motion) -> Self;

    /// Keeps a child that a render removed until its exit ended.
    #[must_use]
    fn keeps_leaving(self) -> Self;

    /// Fills with `fill` under the pointer, blending from nothing. For an
    /// element with no fill of its own; one given after this call (a row
    /// that is the selected one) takes its place. The fill and the border
    /// blend when a render changes them, too.
    #[must_use]
    fn hover_fill(self, fill: Color) -> Self;

    /// Fills with `fill` under the pointer, blending from the fill the
    /// element has: for one that always has a fill of its own.
    #[must_use]
    fn hover_tint(self, fill: Color) -> Self;

    /// A row that is one of several to choose from: it has `surface`
    /// while it is the `selected` one, and fills with `hover` under the
    /// pointer while it is not. The selection blends from one row to the
    /// other: both draw the same fill and border, clear or not.
    #[must_use]
    fn selectable(self, selected: bool, surface: Surface, hover: Color) -> Self;

    /// A control that is pressed dims for as long as it is held, and
    /// comes back when it is let go.
    #[must_use]
    fn pressable(self) -> Self;

    /// A row a finger presses: it fills with `fill` for as long as it is
    /// held, blending from nothing. For an element with no fill of its own.
    #[must_use]
    fn press_fill(self, fill: Color) -> Self;

    /// A control the keyboard can stand on shows a ring in `ring` while
    /// it does.
    #[must_use]
    fn ringed(self, ring: Color) -> Self;

    /// The same ring while `on`: for a part of a control that is ringed in
    /// place of the whole.
    #[must_use]
    fn ringed_while(self, on: bool, ring: Color) -> Self;

    /// The same ring outside of the element, for one that has no edge of
    /// its own to draw it along.
    #[must_use]
    fn ringed_apart(self, ring: Color) -> Self;

    /// One of these rings of what is drawn `scale` as large as it is laid out: on the
    /// screen it is as wide as every other.
    #[must_use]
    fn ringed_in_scale(self, ring: Color, place: Ring, scale: f32) -> Self;

    /// Without any of these rings, and at once without the one it had. It keeps the
    /// keyboard. For what has had no ring otherwise: of two transitions of a ring the
    /// toolkit takes the first.
    #[must_use]
    fn ringed_no_more(self) -> Self;

    /// Follows the changes of its colours, opacity and shadow that a
    /// render makes: for what shows a state and has no fill of the
    /// pointer's ([`Self::hover_fill`] blends its own).
    #[must_use]
    fn follows_state(self) -> Self;
}

macro_rules! animated {
    ($($builder:ty),* $(,)?) => {$(
        impl Animated for $builder {
            fn entering(self, motion: Motion, enter: Enter) -> Self {
                match motion.enter(enter) {
                    Some(animation) => self.animation(animation),
                    None => self,
                }
            }

            fn leaving(self, motion: Motion, exit: Exit) -> Self {
                match motion.exit(exit) {
                    Some(animation) => self.exit_animation(animation),
                    None => self,
                }
            }

            fn unfolds(self, motion: Motion) -> Self {
                let width = Transition::width()
                    .duration_ms(motion.moving(duration::BASE))
                    .easing(easing::STANDARD);
                self.transition(width)
            }

            fn keeps_leaving(self) -> Self {
                self.presence()
            }

            fn hover_fill(self, fill: Color) -> Self {
                self.background(clear(fill))
                    .hovered(move |style| style.background(fill))
                    .transition(self::fill())
                    .transition(stroke())
            }

            fn hover_tint(self, fill: Color) -> Self {
                self.hovered(move |style| style.background(fill))
                    .transition(self::fill())
                    .transition(stroke())
            }

            fn selectable(self, selected: bool, surface: Surface, hover: Color) -> Self {
                let row = self.rounded(surface.radius);
                let row = if selected {
                    row.background(surface.fill)
                        .border_inside(1.0, surface.border)
                } else {
                    row.background(clear(hover))
                        .border_inside(1.0, clear(surface.border))
                        .hovered(move |style| style.background(hover))
                };
                row.transition(self::fill()).transition(stroke())
            }

            fn pressable(self) -> Self {
                self.active(|style| style.opacity(PRESSED_OPACITY))
                    .transition(dim())
            }

            fn press_fill(self, fill: Color) -> Self {
                self.background(clear(fill))
                    .active(move |style| style.background(fill))
                    .transition(self::fill())
            }

            fn ringed(self, ring: Color) -> Self {
                self.ringed_in_scale(ring, Ring::Within, 1.0)
            }

            fn ringed_while(self, on: bool, ring: Color) -> Self {
                let ring = if on { ring } else { clear(ring) };
                self.outline(Outline::new(FOCUS_RING.0, ring).offset(FOCUS_RING.1))
                    .transition(self::ring())
            }

            fn ringed_apart(self, ring: Color) -> Self {
                self.ringed_in_scale(ring, Ring::Apart, 1.0)
            }

            fn ringed_in_scale(self, ring: Color, place: Ring, scale: f32) -> Self {
                let offset = match place {
                    Ring::Within => FOCUS_RING.1,
                    Ring::Apart => FOCUS_RING_APART,
                };
                let times = 1.0 / scale;
                let line = Outline::new(FOCUS_RING.0 * times, ring).offset(offset * times);
                self.focus_visible(move |style| style.outline(line))
                    .transition(self::ring())
            }

            fn ringed_no_more(self) -> Self {
                self.focus_visible(|style| style)
                    .transition(self::ring().duration(Duration::ZERO))
            }

            fn follows_state(self) -> Self {
                self.transition(state_fill())
                    .transition(state_stroke())
                    .transition(state_dim())
                    .transition(glow())
            }
        }
    )*};
}

animated!(Button, Row, Column, Stack, Slider, ScrollVertical);
