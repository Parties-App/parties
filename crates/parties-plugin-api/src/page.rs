//! A page of a plugin as a client draws it (docs/architecture/21-plugins.md,
//! section 5.2; the words are those of `wit/client.wit`).
//!
//! - [`Page::check`] is the only way to one: whoever has a [`Page`] has one
//!   that keeps every rule, and in whose texts there is nothing but what can
//!   be read;
//! - [`Difference`] is what makes one page of another, by the keys of the
//!   nodes;
//! - [`Names`] is what a page uses and somebody has to bring;
//! - [`Action`] is what a person did on it;
//! - [`Cues`] is how many of its sounds are heard.
//!
//! Nothing here knows what a page comes from. It is made of plain values, for
//! a client that runs no plugins gets it from its server.

mod action;
mod check;
mod cues;
mod difference;
mod style;
mod words;

use std::collections::{BTreeSet, HashMap};

use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;

/// A text a person reads, in the form of the protocol.
pub use parties_proto::v2::PluginText as Text;
/// A stretch of the time of the party.
pub use parties_proto::v2::PluginTimed as Timed;

pub use self::action::Action;
pub use self::check::{NodeFault, PageFault};
pub use self::cues::Cues;
pub use self::difference::{Changed, Difference, Moved, New, Spot};
pub use self::style::{
    Align, Color, Curve, Entrance, Fill, Justify, Length, Motion, Placement, Shadow, Sides, Style,
    ThemeColor,
};
use self::words::is_empty;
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
            names.members.extend(node.members());
            match node.element.picture() {
                Some(Picture::Packed(name)) => names.packed.insert(name),
                Some(Picture::Given(name)) => names.given.insert(name),
                None => false,
            };
        }
        names
    }

    /// The texts that are read out when this page takes the place of `before`,
    /// in the order they have on it: of each that is to be [`said`](Label::said)
    /// what is [read of it](Node::read), if that was another one under its key
    /// before, or none. Where it lies, how it looks and whether it can be seen
    /// does not matter. One that is empty is left out; a message may still
    /// become an empty text, which is for whoever makes texts of them to see.
    ///
    /// On the first page of a run nothing is said, and `before` is `None`. A
    /// page is the first one when it comes with the news that its run is open,
    /// also when a page of an earlier run is still on the screen.
    pub fn said_after<'a>(&'a self, before: Option<&'a Self>) -> impl Iterator<Item = &'a Text> {
        let labels = |page: &'a Self| {
            page.nodes.iter().filter_map(|node| match &node.element {
                Element::Text(label) => Some((node.key.as_str(), label.said, node.read()?)),
                _ => None,
            })
        };
        let earlier: HashMap<_, _> = before
            .into_iter()
            .flat_map(labels)
            .map(|(key, _, text)| (key, text))
            .collect();
        let has_changed = move |key, text| before.is_some() && earlier.get(key) != Some(&text);
        labels(self)
            .filter(|(_, said, text)| *said && !is_empty(text))
            .filter(move |(key, _, text)| has_changed(*key, *text))
            .map(|(_, _, text)| text)
    }

    /// Whether an action is one a person can do on this page. Of all but [`Action::MovedTo`] only the action
    /// itself is looked at.
    #[must_use]
    pub fn takes(&self, action: &Action) -> bool {
        action.is_possible()
            && match action {
                Action::MovedTo(key, before) => self.is_moved_in_a_list(key, before.as_deref()),
                _ => true,
            }
    }

    /// Whether a list whose things can be moved has what has this key, and
    /// another one with that of `before`, if there is one. It may stand there
    /// already.
    fn is_moved_in_a_list(&self, key: &str, before: Option<&str>) -> bool {
        let mut lists = self
            .nodes
            .iter()
            .filter(|node| matches!(node.element, Element::Scroll(Scroll { movable: true, .. })));
        lists.any(|list| {
            let keys = || (list.children.iter()).map(|child| &*self.nodes[*child as usize].key);
            let has = |wanted: &str| keys().any(|one| one == wanted);
            has(key) && before.is_none_or(|before| before != key && has(before))
        })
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
    /// What is read out of it in place of what stands there.
    pub name: Option<Text>,
    /// What it is.
    pub element: Element,
    /// How it looks.
    pub style: Style,
    /// What lies in it, by the places in the list of the page.
    pub children: Vec<u32>,
}

impl Node {
    /// What is read out of it to whoever does not see it: its name, or the text
    /// of its element. A picture and a symbol without a name are decoration, an
    /// avatar without one is the name of its member, and a clock its time.
    ///
    /// With an empty name nothing is read of it. Something a person can use has
    /// its own text then. A name that is a message may still become an empty
    /// text, and whoever makes texts of messages does the same with it.
    #[must_use]
    pub fn read(&self) -> Option<&Text> {
        let counts = |name: &&Text| !(self.element.is_used() && is_empty(name));
        let name = self.name.as_ref().filter(counts);
        name.or_else(|| self.element.text())
    }

    /// Its name and the text of its element.
    fn texts(&self) -> impl Iterator<Item = &Text> {
        self.name.iter().chain(self.element.text())
    }

    /// The members it shows or names.
    fn members(&self) -> impl Iterator<Item = u64> + '_ {
        let shown = match self.element {
            Element::Avatar(member) => Some(member),
            _ => None,
        };
        let messages = self.texts().filter_map(|text| match &text.kind {
            Some(Kind::Message(message)) => Some(message),
            _ => None,
        });
        let named = messages
            .flat_map(|message| &message.arguments)
            .filter_map(|argument| match argument.value {
                Some(Value::MemberId(member)) => Some(member),
                _ => None,
            });
        shown.into_iter().chain(named)
    }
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
    Scroll(Scroll),
    /// A text.
    Text(Label),
    /// A picture. Without a [name](Node::name) it is decoration.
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

    /// Whether a person can do something with it, for which they have to know
    /// what it is.
    #[must_use]
    pub fn is_used(&self) -> bool {
        matches!(
            self,
            Self::Button(_)
                | Self::Link(_)
                | Self::TextField(_)
                | Self::Slider(_)
                | Self::Toggle(_)
        )
    }

    /// The text a person reads of it.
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
}

/// Where the file of a picture comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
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

/// See [`Element::Scroll`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scroll {
    /// Whether it is a row or a column.
    pub axis: Axis,
    /// A person can give what lies in it another order. The page stays as it is
    /// until its plugin has heard of that ([`Action::MovedTo`]) and made a new one.
    pub movable: bool,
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
    /// The name of a thing among others.
    Label,
    /// What stands under such a name.
    Detail,
    /// What is read, and stands out.
    Strong,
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
    /// Where its lines lie in the node, one line in a wider node too.
    pub align: TextAlign,
    /// It is read out when it changes ([`Page::said_after`]).
    pub said: bool,
}

/// Where the lines of a text lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    /// At the side of [`Align::Start`].
    Start,
    /// In the middle.
    Center,
    /// At the side of [`Align::End`].
    End,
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
    /// Only the symbol is drawn, and the label is what the button is called. It
    /// counts with a symbol and without a face.
    pub bare: bool,
    /// How much it stands out.
    pub weight: Weight,
    /// It can be pressed.
    pub enabled: bool,
}

/// See [`Element::TextField`].
#[derive(Clone, Debug, PartialEq)]
pub struct TextField {
    /// What belongs into it. It stands in the field while that is empty.
    pub label: Text,
    /// What the client part wants in it.
    pub value: String,
    /// The most characters.
    pub most: u16,
    /// A symbol of the client.
    pub icon: Option<String>,
    /// It has a button that empties it.
    pub clear: bool,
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
    /// What it is for.
    pub role: TextRole,
}
