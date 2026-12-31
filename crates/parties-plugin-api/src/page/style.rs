//! How a node of a page looks, where it is and how it gets there.

/// A colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// Of the client.
    Theme(ThemeColor),
    /// Red, green, blue and how much of it is seen.
    Rgba([u8; 4]),
}

/// The colours of the client, which follow its theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeColor {
    /// Behind everything.
    Surface,
    /// Of what lies on it.
    Raised,
    /// Between two things.
    Line,
    /// Of texts.
    Ink,
    /// Of texts at the side.
    QuietInk,
    /// Of what matters.
    Accent,
    /// It went well.
    Good,
    /// It may go wrong.
    Warning,
    /// It went wrong.
    Danger,
}

/// What a thing is filled with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    /// One colour.
    Solid(Color),
    /// From one colour to another, this way.
    Linear {
        /// The direction.
        degrees: f32,
        /// Where it begins.
        from: Color,
        /// Where it ends.
        to: Color,
    },
    /// From the middle outwards.
    Radial {
        /// In the middle.
        from: Color,
        /// At the edge.
        to: Color,
    },
}

/// How long a side is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    /// As long as what is in it.
    Content,
    /// A share of what is left over.
    Share(f32),
    /// Exactly so long.
    Pixels(f32),
}

/// Where things stand across the direction they follow each other in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// At the beginning.
    Start,
    /// In the middle.
    Center,
    /// At the end.
    End,
    /// From one end to the other.
    Stretch,
}

/// Where they stand along it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Justify {
    /// At the beginning.
    Start,
    /// In the middle.
    Center,
    /// At the end.
    End,
    /// With what is left over between them.
    Between,
}

/// What a thing throws on what is behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shadow {
    /// Of what lies on something, as a card on a table.
    Small,
    /// Of what floats over everything.
    Large,
}

/// A measure for each side of a thing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sides {
    /// Above it.
    pub top: f32,
    /// At its right.
    pub right: f32,
    /// Below it.
    pub bottom: f32,
    /// At its left.
    pub left: f32,
}

/// How a node looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// How wide it is.
    pub width: Length,
    /// How high it is.
    pub height: Length,
    /// Between what lies in it.
    pub gap: f32,
    /// Around that.
    pub padding: Sides,
    /// See [`Align`].
    pub align: Align,
    /// See [`Justify`].
    pub justify: Justify,
    /// What is behind it.
    pub fill: Option<Fill>,
    /// The colour of texts and symbols.
    pub ink: Option<Color>,
    /// The colour of the line around it.
    pub border: Option<Color>,
    /// Of its corners.
    pub radius: f32,
    /// See [`Shadow`].
    pub shadow: Option<Shadow>,
    /// 0 to 1.
    pub opacity: f32,
    /// Where it is in the scene it lies in. In anything else it says nothing.
    pub place: Option<Placement>,
    /// How it comes to new values. Without it, at once.
    pub motion: Option<Motion>,
    /// Where it comes from when it first appears.
    pub entrance: Option<Entrance>,
}

impl Default for Style {
    /// Of something that takes the room it needs and shows nothing of itself.
    fn default() -> Self {
        Self {
            width: Length::Content,
            height: Length::Content,
            gap: 0.0,
            padding: Sides::default(),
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
}

/// The middle of a thing, in the coordinates of its scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// From the left.
    pub x: f32,
    /// From the top.
    pub y: f32,
    /// How far it is turned.
    pub degrees: f32,
    /// How much larger it is than it is.
    pub scale: f32,
    /// What is above others hides them.
    pub above: i16,
}

/// How something goes from one value to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// As fast at the end as at the beginning.
    Linear,
    /// It begins and ends slowly.
    Smooth,
    /// It goes a little too far and comes back.
    Settle,
}

/// How something comes to a new value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Motion {
    /// How long it takes.
    pub ms: u16,
    /// How long it waits before.
    pub delay_ms: u16,
    /// See [`Curve`].
    pub curve: Curve,
}

/// Where something comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entrance {
    /// Another place in the scene.
    pub place: Option<Placement>,
    /// How much of it is seen there.
    pub opacity: f32,
}
