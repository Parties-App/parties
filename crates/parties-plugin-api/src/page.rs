//! A page of a plugin as a client draws it (docs/architecture/21-plugins.md,
//! section 5.2; the words are those of `wit/client.wit`).
//!
//! - [`Page::check`] is the only way to one: whoever has a [`Page`] has one
//!   that keeps every rule, and in whose texts there is nothing but what can
//!   be read;
//! - [`Difference`] is what makes one page of another, by the keys of the
//!   nodes;
//! - [`Names`] is what a page uses and somebody has to bring;
//! - [`Action`] is what a person did on it.
//!
//! Nothing here knows what a page comes from. It is made of plain values, for
//! a client that runs no plugins gets it from its server.

mod action;
mod check;
mod difference;
mod words;

use std::collections::BTreeSet;

use parties_proto::v2::PluginText;
use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;

/// A text a person reads, in the form of the protocol.
pub use parties_proto::v2::PluginText as Text;
/// A stretch of the time of the party.
pub use parties_proto::v2::PluginTimed as Timed;

pub use self::action::Action;
pub use self::check::{NodeFault, PageFault};
pub use self::difference::{Changed, Difference, Moved, New, Spot};
pub use crate::place::is_packed_sound;

/// A page that keeps every rule. The one that was there before the first has no
/// nodes; every other has a root.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// Each before what lies in it, and that in its order: two pages that look
    /// alike are equal.
    nodes: Vec<Node>,
}

impl Page {
    /// The nodes. The first one is the root, and each stands before those that
    /// lie in it.
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// What the page uses that is not in it.
    #[must_use]
    pub fn names(&self) -> Names<'_> {
        let mut names = Names::default();
        for node in &self.nodes {
            names.members.extend(node.element.members());
            match node.element.picture() {
                Some(Picture::Packed(name)) => names.packed.insert(name),
                Some(Picture::Given(name)) => names.given.insert(name),
                None => false,
            };
        }
        names
    }
}

/// What a page uses and its client has to bring. The sounds are not among it:
/// a page asks for each when it is to be heard.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names<'a> {
    /// Members whose picture or name is shown.
    pub members: BTreeSet<u64>,
    /// Pictures of the package, by their paths below `assets/`.
    pub packed: BTreeSet<&'a str>,
    /// Pictures the server part gave the activity: no more than one can have.
    pub given: BTreeSet<&'a str>,
}

/// One thing of a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// The same thing in the next page has the same key.
    pub key: String,
    /// What it is.
    pub element: Element,
    /// How it looks.
    pub style: Style,
    /// What lies in it, by the places in the list of the page.
    pub children: Vec<u32>,
}

/// What a node is.
#[derive(Clone, Debug, PartialEq)]
pub enum Element {
    /// What lies in it is beside each other.
    Row,
    /// Below each other.
    Column,
    /// On top of each other.
    Stack,
    /// A picture with coordinates of its own.
    Scene(Size),
    /// A row or a column that scrolls.
    Scroll(Axis),
    /// A text.
    Text(Label),
    /// A picture.
    Image(Picture),
    /// A symbol of the client.
    Icon(String),
    /// The picture of a member.
    Avatar(u64),
    /// Something to press.
    Button(Button),
    /// Something to write into.
    TextField(TextField),
    /// A number to choose.
    Slider(Slider),
    /// Something to turn on and off.
    Toggle(Toggle),
    /// How far something is.
    Progress(Progress),
    /// Time that counts by itself.
    Clock(Clock),
    /// A page of the web.
    Link(Link),
    /// A line between others.
    Divider,
}

/// The text of an element, borrowed as the element is. Every kind is named, so
/// that a new one is asked whether it has one.
macro_rules! the_text {
    ($element:expr) => {
        match $element {
            Self::Text(Label { text, .. })
            | Self::Button(Button { label: text, .. })
            | Self::TextField(TextField { label: text, .. })
            | Self::Slider(Slider { label: text, .. })
            | Self::Toggle(Toggle { label: text, .. })
            | Self::Progress(Progress { label: text, .. })
            | Self::Link(Link { label: text, .. }) => Some(text),
            Self::Row
            | Self::Column
            | Self::Stack
            | Self::Scene(_)
            | Self::Scroll(_)
            | Self::Image(_)
            | Self::Icon(_)
            | Self::Avatar(_)
            | Self::Clock(_)
            | Self::Divider => None,
        }
    };
}

impl Element {
    /// Whether anything can lie in it.
    #[must_use]
    pub fn holds_others(&self) -> bool {
        matches!(
            self,
            Self::Row | Self::Column | Self::Stack | Self::Scene(_) | Self::Scroll(_)
        )
    }

    /// The text a person reads or hears of it.
    #[must_use]
    pub fn text(&self) -> Option<&Text> {
        the_text!(self)
    }

    fn text_mut(&mut self) -> Option<&mut Text> {
        the_text!(self)
    }

    /// The picture that is shown.
    #[must_use]
    pub fn picture(&self) -> Option<&Picture> {
        match self {
            Self::Image(picture) => Some(picture),
            Self::Button(button) => button.face.as_ref(),
            _ => None,
        }
    }

    /// The members it shows.
    fn members(&self) -> impl Iterator<Item = u64> + '_ {
        let shown = match self {
            Self::Avatar(member) => Some(*member),
            _ => None,
        };
        let arguments = match self.text() {
            Some(PluginText {
                kind: Some(Kind::Message(message)),
            }) => message.arguments.as_slice(),
            _ => &[],
        };
        let named = arguments
            .iter()
            .filter_map(|argument| match argument.value {
                Some(Value::MemberId(member)) => Some(member),
                _ => None,
            });
        shown.into_iter().chain(named)
    }
}

/// Where the file of a picture comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picture {
    /// The package, by the path below `assets/`.
    Packed(String),
    /// The server part, by the name it gave it.
    Given(String),
}

/// How large something is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    /// From left to right.
    pub width: f32,
    /// From top to bottom.
    pub height: f32,
}

/// Which way something goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// From left to right.
    Horizontal,
    /// From top to bottom.
    Vertical,
}

/// A role of the client's typography.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    /// Of a page.
    Title,
    /// Of a part of it.
    Heading,
    /// What is read.
    Body,
    /// What is beside something.
    Caption,
    /// Digits that change.
    Number,
}

/// A text in a role.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// What it says.
    pub text: Text,
    /// What it is for.
    pub role: TextRole,
    /// Lines before it is cut; 0 for as many as it needs.
    pub lines: u8,
}

/// How much a button wants to be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// What most people want.
    Primary,
    /// One of several.
    Normal,
    /// Something at the side.
    Quiet,
    /// What cannot be taken back.
    Danger,
}

/// See [`Element::Button`].
#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    /// What it does.
    pub label: Text,
    /// A symbol of the client.
    pub icon: Option<String>,
    /// A picture in place of the label.
    pub face: Option<Picture>,
    /// How much it stands out.
    pub weight: Weight,
    /// It can be pressed.
    pub enabled: bool,
}

/// See [`Element::TextField`].
#[derive(Clone, Debug, PartialEq)]
pub struct TextField {
    /// What belongs into it.
    pub label: Text,
    /// What the client part wants in it.
    pub value: String,
    /// The most characters.
    pub most: u16,
}

/// See [`Element::Slider`].
#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    /// What it changes.
    pub label: Text,
    /// Where it stands. Between two steps it is shown there, until it is moved.
    pub value: f32,
    /// At its beginning.
    pub least: f32,
    /// At its end, which is more.
    pub most: f32,
    /// From one place to the next, counted from the beginning; 0 when it
    /// stands anywhere. The end is a place too, whether a step leads there or
    /// not.
    pub step: f32,
    /// It can be moved.
    pub enabled: bool,
}

/// See [`Element::Toggle`].
#[derive(Clone, Debug, PartialEq)]
pub struct Toggle {
    /// What it turns on.
    pub label: Text,
    /// It is on.
    pub on: bool,
    /// It can be turned.
    pub enabled: bool,
}

/// See [`Element::Progress`].
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// What goes on.
    pub label: Text,
    /// How it looks.
    pub shape: Shape,
    /// How far it is.
    pub value: ProgressValue,
}

/// The look of a [`Progress`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A line that fills.
    Bar,
    /// Around what lies in the same stack.
    Ring,
}

/// How far something is.
#[derive(Clone, Debug, PartialEq)]
pub enum ProgressValue {
    /// 0 to 1.
    Fixed(f32),
    /// It fills by itself.
    Timed(Timed),
    /// It empties by itself.
    Left(Timed),
}

/// See [`Element::Clock`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    /// In the time of the party.
    pub target_ms: u64,
    /// It counts what has passed since then, and not what is left.
    pub up: bool,
    /// What it is for.
    pub role: TextRole,
}

/// See [`Element::Link`].
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// What is behind it.
    pub label: Text,
    /// One of those `parties_proto::links::is_link` takes. A person is shown
    /// all of it before it is opened, for the label is the plugin's word.
    pub url: String,
}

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
    pub padding: f32,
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
    /// It throws one.
    pub shadow: bool,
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
            padding: 0.0,
            align: Align::Start,
            justify: Justify::Start,
            fill: None,
            ink: None,
            border: None,
            radius: 0.0,
            shadow: false,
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
