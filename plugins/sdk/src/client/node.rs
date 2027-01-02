//! One thing of a page, with what lies in it.

use super::handlers::Handler;
use super::style;
use crate::text::Text;
use crate::wit::client::parties::plugin::ui::{
    Button, Clock, Element, Label, Link, Picture, Place, Progress, Scroll as Axis, Size, Slider,
    Style, TextField, Toggle,
};

/// A node of any kind: what [`ClientPart::page`](super::ClientPart::page)
/// gives, and what lies in others. `.into()` makes one of every node.
pub type Any = Element;

/// One thing of a page. `A` is what can be done on the page
/// ([`ClientPart::Act`](super::ClientPart::Act)), and `K` the kind of the
/// node, which says what else can be set of it.
///
/// What follows is there for every kind, and returns the node, so that one
/// stands behind the other.
pub struct Node<A, K = Any> {
    pub(super) key: Option<String>,
    pub(super) name: Option<Text>,
    pub(super) style: Style,
    pub(super) handler: Option<Handler<A>>,
    pub(super) children: Vec<Node<A>>,
    pub(super) kind: K,
}

/// Its children are beside each other.
pub struct Row;
/// Its children are below each other.
pub struct Column;
/// Its children are on top of each other.
pub struct Stack;
/// A picture with coordinates of its own.
pub struct Scene(pub(super) Size);
/// A row or a column that scrolls.
pub struct Scroll(pub(super) Axis);
/// A picture.
pub struct Image(pub(super) Picture);
/// A symbol of the client.
pub struct Icon(pub(super) String);
/// The picture of a member.
pub struct Avatar(pub(super) u64);
/// A line between others.
pub struct Divider;

/// A kind that has others in it.
pub trait Holds {}

/// A node of each of these kinds is one of any kind.
macro_rules! kinds {
    ($($kind:ident: $value:pat => $element:expr,)*) => {
        $(impl<A> From<Node<A, $kind>> for Node<A> {
            fn from(node: Node<A, $kind>) -> Self {
                let $value = node.kind;
                Self {
                    key: node.key,
                    name: node.name,
                    style: node.style,
                    handler: node.handler,
                    children: node.children,
                    kind: $element,
                }
            }
        })*
    };
}

kinds! {
    Row: Row => Element::Row,
    Column: Column => Element::Column,
    Stack: Stack => Element::Stack,
    Scene: Scene(size) => Element::Scene(size),
    Scroll: Scroll(scroll) => Element::Scroll(scroll),
    Label: label => Element::Text(label),
    Image: Image(picture) => Element::Image(picture),
    Icon: Icon(name) => Element::Icon(name),
    Avatar: Avatar(member) => Element::Avatar(member),
    Button: button => Element::Button(button),
    TextField: field => Element::TextField(field),
    Slider: slider => Element::Slider(slider),
    Toggle: toggle => Element::Toggle(toggle),
    Progress: progress => Element::Progress(progress),
    Clock: clock => Element::Clock(clock),
    Link: link => Element::Link(link),
    Divider: Divider => Element::Divider,
}

impl Holds for Row {}
impl Holds for Column {}
impl Holds for Stack {}
impl Holds for Scene {}
impl Holds for Scroll {}

impl<A, K> Node<A, K> {
    pub(super) fn new(kind: K) -> Self {
        Self {
            key: None,
            name: None,
            style: style::plain(),
            handler: None,
            children: Vec::new(),
            kind,
        }
    }

    pub(super) fn meaning(mut self, handler: Handler<A>) -> Self {
        self.handler = Some(handler);
        self
    }

    /// The name of the same thing on every page, such as the card that flies
    /// from the deck to a hand, or the row of a song: the thing with this key
    /// on the last page becomes this one, wherever it was. It is for the whole
    /// page. What has none goes by its kind and its place among its
    /// neighbours, which is right for what stays where it is.
    ///
    /// What is done to a thing goes by its key as well. Of a button that takes
    /// the place of another one under the finger a press means nothing, for it
    /// was not there
    /// ([`PRESS_MEANT_BEFORE_MS`](super::PRESS_MEANT_BEFORE_MS)). When two that
    /// were both there change places, no key helps: what costs something says
    /// in its value what it was pressed for.
    ///
    /// A second one with the same key on a page is another thing.
    #[must_use]
    pub fn key(mut self, key: impl ToString) -> Self {
        self.key = Some(key.to_string());
        self
    }

    /// What is read out of it to whoever does not see the page. A picture and
    /// a symbol without a name are decoration. On what holds others it makes
    /// one thing of them: "Frost, 3,160 chips". An empty one says that nothing
    /// is read of it.
    #[must_use]
    pub fn name(mut self, name: impl Into<Text>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub(super) fn styled(mut self, change: impl FnOnce(&mut Style)) -> Self {
        change(&mut self.style);
        self
    }

    /// Where it lies in a [`scene`](super::build::scene), its middle there.
    /// Only what lies directly in a scene has a place.
    #[must_use]
    pub fn place(self, place: Place) -> Self {
        self.styled(|style| style.place = Some(place))
    }
}

impl<A, K: Holds> Node<A, K> {
    /// Puts something in, behind what is there.
    #[must_use]
    pub fn with(mut self, child: impl Into<Node<A>>) -> Self {
        self.children.push(child.into());
        self
    }

    /// Puts in all of these. An `Option` is none or one of them.
    #[must_use]
    pub fn with_all<C: Into<Node<A>>>(mut self, children: impl IntoIterator<Item = C>) -> Self {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }
}
