//! How a node looks, where it lies in a scene and how it gets there.

use super::node::{Holds, Node};
use crate::wit::client::parties::plugin::ui::{
    Align, Color, Curve, Entrance, Fill, Justify, Length, Motion, Place, Shadow, Style, ThemeColor,
};

/// A node nothing was said about: as large as what is in it.
pub(super) fn plain() -> Style {
    Style {
        width: Length::Content,
        height: Length::Content,
        gap: 0.0,
        padding: (0.0, 0.0, 0.0, 0.0),
        align: Align::Start,
        justify: Justify::Start,
        fill: None,
        ink: None,
        border: None,
        radius: 0.0,
        shadow: None,
        opacity: 1.0,
        place: None,
        motion: None,
        entrance: None,
    }
}

/// A share of what is left over, beside the shares of the others.
#[must_use]
pub fn share(share: f32) -> Length {
    Length::Share(share)
}

/// A colour of the plugin's own. Those of [`ThemeColor`] follow the theme.
#[must_use]
pub fn rgb(red: u8, green: u8, blue: u8) -> Color {
    rgba(red, green, blue, u8::MAX)
}

/// The same, with how much it covers: 0 for nothing, 255 for all.
#[must_use]
pub fn rgba(red: u8, green: u8, blue: u8, alpha: u8) -> Color {
    Color::Rgba((red, green, blue, alpha))
}

/// From one colour to another, in the direction of so many degrees.
#[must_use]
pub fn linear(degrees: f32, from: impl Into<Color>, to: impl Into<Color>) -> Fill {
    Fill::Linear((degrees, from.into(), to.into()))
}

/// From one colour in the middle to another at the edge.
#[must_use]
pub fn radial(from: impl Into<Color>, to: impl Into<Color>) -> Fill {
    Fill::Radial((from.into(), to.into()))
}

/// A place in a scene, in its coordinates.
#[must_use]
pub fn place(x: f32, y: f32) -> Place {
    Place {
        x,
        y,
        degrees: 0.0,
        scale: 1.0,
        above: 0,
    }
}

/// How something comes to new values: in so many milliseconds.
#[must_use]
pub fn motion(ms: u16) -> Motion {
    Motion {
        ms,
        delay_ms: 0,
        curve: Curve::Smooth,
    }
}

impl Place {
    /// Turned by so many degrees.
    #[must_use]
    pub fn turned(mut self, degrees: f32) -> Self {
        self.degrees = degrees;
        self
    }

    /// Enlarged by this, or made smaller below 1.
    #[must_use]
    pub fn scaled(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// Above what has less here. Of several the one that comes later on the
    /// page is above.
    #[must_use]
    pub fn above(mut self, above: i16) -> Self {
        self.above = above;
        self
    }
}

impl Motion {
    /// It begins after so many milliseconds.
    #[must_use]
    pub fn after(mut self, ms: u16) -> Self {
        self.delay_ms = ms;
        self
    }

    /// Of another [`Curve`] than `Smooth`.
    #[must_use]
    pub fn along(mut self, curve: Curve) -> Self {
        self.curve = curve;
        self
    }
}

impl From<f32> for Length {
    fn from(pixels: f32) -> Self {
        Self::Pixels(pixels)
    }
}

impl From<ThemeColor> for Color {
    fn from(color: ThemeColor) -> Self {
        Self::Theme(color)
    }
}

impl From<ThemeColor> for Fill {
    fn from(color: ThemeColor) -> Self {
        Self::Solid(color.into())
    }
}

impl From<Color> for Fill {
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}

/// Measures are in logical pixels, or in the coordinates of the scene around
/// them. One that is no number or out of its range is brought into it.
impl<A, K> Node<A, K> {
    /// How wide it is: pixels (`120.0`), a [`share`], or `Length::Content`.
    #[must_use]
    pub fn width(self, width: impl Into<Length>) -> Self {
        let width = width.into();
        self.styled(|style| style.width = width)
    }

    /// How high it is.
    #[must_use]
    pub fn height(self, height: impl Into<Length>) -> Self {
        let height = height.into();
        self.styled(|style| style.height = height)
    }

    /// The room between its edge and what is in it, on every side.
    #[must_use]
    pub fn padding(self, all: f32) -> Self {
        self.paddings(all, all, all, all)
    }

    /// The same for each side.
    #[must_use]
    pub fn paddings(self, top: f32, right: f32, bottom: f32, left: f32) -> Self {
        self.styled(|style| style.padding = (top, right, bottom, left))
    }

    /// What is behind it.
    #[must_use]
    pub fn fill(self, fill: impl Into<Fill>) -> Self {
        let fill = fill.into();
        self.styled(|style| style.fill = Some(fill))
    }

    /// The colour of a text, a symbol, a bar and a ring.
    #[must_use]
    pub fn ink(self, ink: impl Into<Color>) -> Self {
        let ink = ink.into();
        self.styled(|style| style.ink = Some(ink))
    }

    /// The colour of a line around it.
    #[must_use]
    pub fn border(self, border: impl Into<Color>) -> Self {
        let border = border.into();
        self.styled(|style| style.border = Some(border))
    }

    /// How round its corners are.
    #[must_use]
    pub fn radius(self, radius: f32) -> Self {
        self.styled(|style| style.radius = radius)
    }

    /// What it throws on what is behind it.
    #[must_use]
    pub fn shadow(self, shadow: Shadow) -> Self {
        self.styled(|style| style.shadow = Some(shadow))
    }

    /// How much of it is seen, 0 to 1.
    #[must_use]
    pub fn opacity(self, opacity: f32) -> Self {
        self.styled(|style| style.opacity = opacity)
    }

    /// Goes to new values by itself: another place in a scene, another size,
    /// colour or opacity. Without it they are there at once. It needs a
    /// [`key`](Self::key), unless it always is at the same place of the page.
    #[must_use]
    pub fn motion(self, motion: Motion) -> Self {
        self.styled(|style| style.motion = Some(motion))
    }

    /// Comes from there when it is new on the page, with its
    /// [`motion`](Self::motion).
    #[must_use]
    pub fn comes_from(self, place: Place) -> Self {
        self.styled(|style| {
            let opacity = style.entrance.as_ref().map_or(1.0, |from| from.opacity);
            let place = Some(place);
            style.entrance = Some(Entrance { place, opacity });
        })
    }

    /// Comes out of nothing when it is new, with its [`motion`](Self::motion).
    #[must_use]
    pub fn fades_in(self) -> Self {
        self.styled(|style| {
            let place = style.entrance.and_then(|from| from.place);
            let opacity = 0.0;
            style.entrance = Some(Entrance { place, opacity });
        })
    }
}

impl<A, K: Holds> Node<A, K> {
    /// The room between what is in it.
    #[must_use]
    pub fn gap(self, gap: f32) -> Self {
        self.styled(|style| style.gap = gap)
    }

    /// Where what is in it lies across: in a row at the top, in the middle, at
    /// the bottom, or as high as the row.
    #[must_use]
    pub fn align(self, align: Align) -> Self {
        self.styled(|style| style.align = align)
    }

    /// Where it lies along: in a row at the left, in the middle, at the right,
    /// or with the room between.
    #[must_use]
    pub fn justify(self, justify: Justify) -> Self {
        self.styled(|style| style.justify = justify)
    }
}
