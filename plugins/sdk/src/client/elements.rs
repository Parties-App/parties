//! Everything a page can be made of.

use std::ops::RangeInclusive;

use super::handlers::Handler;
use super::node::{Avatar, Column, Divider, Icon, Image, Node, Row, Scene, Scroll, Stack};
use crate::MemberId;
use crate::text::{Text, Timed};
use crate::wit::client::parties::plugin::ui::{
    self, Axis, Button, Clock, Label, Link, Picture, Progress, ProgressValue, Shape, Size, Slider,
    TextAlign, TextField, TextRole, Toggle, Weight,
};

/// What is in it is beside each other.
#[must_use]
pub fn row<A>() -> Node<A, Row> {
    Node::new(Row)
}

/// What is in it is below each other.
#[must_use]
pub fn column<A>() -> Node<A, Column> {
    Node::new(Column)
}

/// What is in it is on top of each other.
#[must_use]
pub fn stack<A>() -> Node<A, Stack> {
    Node::new(Stack)
}

/// A picture with coordinates of its own, which is scaled as a whole to the
/// place it gets. What is in it lies at its [`place`](Node::place), moves
/// with its [`motion`](Node::motion), and is measured in these coordinates.
/// No scene lies in another.
#[must_use]
pub fn scene<A>(width: f32, height: f32) -> Node<A, Scene> {
    Node::new(Scene(Size { width, height }))
}

/// A row or a column that scrolls.
#[must_use]
pub fn scroll<A>(axis: Axis) -> Node<A, Scroll> {
    Node::new(Scroll(ui::Scroll {
        axis,
        movable: false,
    }))
}

/// A column that scrolls and whose things the user can put into another order.
/// Each thing is a value that names it, such as the number of a song, and the
/// node that shows it. `moved` hears which one is to stand before which other
/// one, or at the end. Until a new page comes the order stays as it was; and
/// what was moved may stand there already in the order the plugin has by then.
///
/// The value written as a text is the key of the node.
pub fn sortable<A, T: ToString + Clone + 'static, C: Into<Node<A>>>(
    things: impl IntoIterator<Item = (T, C)>,
    moved: impl Fn(T, Option<T>) -> A + 'static,
) -> Node<A, Scroll> {
    let (things, nodes): (Vec<T>, Vec<Node<A>>) = things
        .into_iter()
        .map(|(thing, node)| {
            let node = node.into().key(thing.to_string());
            (thing, node)
        })
        .unzip();
    let moved = move |thing: usize, before: Option<usize>| {
        let before = before.map(|before| things[before].clone());
        moved(things[thing].clone(), before)
    };
    let handler = Handler::List {
        moved: Box::new(moved),
        // They are known when the page is laid out.
        keys: Vec::new(),
    };
    let scroll = Scroll(ui::Scroll {
        axis: Axis::Vertical,
        movable: true,
    });
    Node::new(scroll).with_all(nodes).meaning(handler)
}

/// A text, in the role [`TextRole::Body`].
pub fn text<A>(text: impl Into<Text>) -> Node<A, Label> {
    Node::new(Label {
        text: text.into(),
        role: TextRole::Body,
        lines: 0,
        align: TextAlign::Start,
        said: false,
    })
}

/// A picture of the package, by its path below `assets/`: `cards/ace.png`.
pub fn packed(name: impl Into<String>) -> Picture {
    Picture::Packed(name.into())
}

/// A picture the server part gave the activity
/// ([`set_picture`](crate::server::Party::set_picture)), by its name.
pub fn given(name: impl Into<String>) -> Picture {
    Picture::Given(name.into())
}

/// A picture. Without a [`name`](Node::name) it is decoration.
#[must_use]
pub fn image<A>(picture: Picture) -> Node<A, Image> {
    Node::new(Image(picture))
}

/// A symbol of the client, such as `bell` or `poker-chip`. One it does not have
/// stays empty. The list of them is in `docs/architecture/21-plugins.md`,
/// section 5.2.
pub fn icon<A>(name: impl Into<String>) -> Node<A, Icon> {
    Node::new(Icon(name.into()))
}

/// The picture of a member, with the ring that says they speak.
#[must_use]
pub fn avatar<A>(member: MemberId) -> Node<A, Avatar> {
    Node::new(Avatar(member))
}

/// A button. Pressed, it says `act` ([`Event::Act`](super::Event::Act)): what
/// it meant on the page the user saw
/// ([`PRESS_MEANT_BEFORE_MS`](super::PRESS_MEANT_BEFORE_MS)). So one that is pressed
/// many times in a row says what to do, `More`, and not what comes of it,
/// `SetTo(6)`.
pub fn button<A>(label: impl Into<Text>, act: A) -> Node<A, Button> {
    let button = Button {
        label: label.into(),
        icon: None,
        face: None,
        bare: false,
        weight: Weight::Normal,
        enabled: true,
    };
    Node::new(button).meaning(Handler::Button(act))
}

/// A picture to press. It is called `label` by whoever does not see it.
pub fn button_with_picture<A>(label: impl Into<Text>, picture: Picture, act: A) -> Node<A, Button> {
    let mut node = button(label, act);
    node.kind.face = Some(picture);
    node
}

/// A field to write into, which shows `label` while it is empty. `value` is
/// what the plugin wants in it: what was typed, or another text in its place.
pub fn field<A>(label: impl Into<Text>, value: impl Into<String>) -> Node<A, TextField> {
    let field = TextField {
        label: label.into(),
        value: value.into(),
        most: 1024,
        icon: None,
        clear: false,
    };
    Node::new(field)
}

/// A slider. `slid` is called with where it was moved to, which the next page
/// has to have as its `value`, or it goes back after a while.
///
/// A range without a length, as from all the chips somebody has to all of them,
/// is shown as a slider that cannot be moved.
pub fn slider<A>(
    label: impl Into<Text>,
    value: f32,
    range: RangeInclusive<f32>,
    slid: impl Fn(f32) -> A + 'static,
) -> Node<A, Slider> {
    let slider = Slider {
        label: label.into(),
        value,
        least: *range.start(),
        most: *range.end(),
        step: 0.0,
        enabled: true,
    };
    Node::new(slider).meaning(Handler::Slider(Box::new(slid)))
}

/// A switch. `turned` is called with what it was turned to, which the next
/// page has to have as `on`, or it goes back after a while.
pub fn toggle<A>(
    label: impl Into<Text>,
    on: bool,
    turned: impl Fn(bool) -> A + 'static,
) -> Node<A, Toggle> {
    let label = label.into();
    let toggle = Toggle {
        label,
        on,
        enabled: true,
    };
    Node::new(toggle).meaning(Handler::Toggle(Box::new(turned)))
}

/// How far something is: a share from 0 to 1, a stretch of time that fills
/// ([`timed`](crate::text::timed)) or one that empties ([`left`]). Both go on
/// by themselves. `label` is for whoever does not see it.
pub fn progress<A>(label: impl Into<Text>, value: impl Into<ProgressValue>) -> Node<A, Progress> {
    Node::new(Progress {
        label: label.into(),
        shape: Shape::Bar,
        value: value.into(),
    })
}

/// The time somebody has left: it is full at the start and empty at the end.
#[must_use]
pub fn left(time: Timed) -> ProgressValue {
    ProgressValue::Left(time)
}

/// Counts down to this moment by itself.
#[must_use]
pub fn countdown<A>(to_ms: u64) -> Node<A, Clock> {
    clock(to_ms, false)
}

/// Counts up from this moment by itself.
#[must_use]
pub fn stopwatch<A>(from_ms: u64) -> Node<A, Clock> {
    clock(from_ms, true)
}

fn clock<A>(target_ms: u64, up: bool) -> Node<A, Clock> {
    Node::new(Clock {
        target_ms,
        up,
        role: TextRole::Number,
    })
}

/// An `http` or `https` address. The client shows the user all of it before it
/// is opened in their browser.
pub fn link<A>(label: impl Into<Text>, url: impl Into<String>) -> Node<A, Link> {
    Node::new(Link {
        label: label.into(),
        url: url.into(),
        role: TextRole::Body,
    })
}

/// A line between others.
#[must_use]
pub fn divider<A>() -> Node<A, Divider> {
    Node::new(Divider)
}

impl From<f32> for ProgressValue {
    fn from(share: f32) -> Self {
        Self::Fixed(share)
    }
}

impl From<Timed> for ProgressValue {
    fn from(time: Timed) -> Self {
        Self::Timed(time)
    }
}

/// What has a role of the client's typography.
macro_rules! with_role {
    ($($kind:ident)*) => {
        $(impl<A> Node<A, $kind> {
            /// What the text is for. The client knows how large and how heavy
            /// that is.
            #[must_use]
            pub fn role(mut self, role: TextRole) -> Self {
                self.kind.role = role;
                self
            }
        })*
    };
}

with_role!(Label Clock Link);

/// What can be turned off.
macro_rules! with_enabled {
    ($($kind:ident)*) => {
        $(impl<A> Node<A, $kind> {
            /// Whether it can be used.
            #[must_use]
            pub fn enabled(mut self, enabled: bool) -> Self {
                self.kind.enabled = enabled;
                self
            }
        })*
    };
}

with_enabled!(Button Slider Toggle);

impl<A> Node<A, Label> {
    /// Cuts it after so many lines.
    #[must_use]
    pub fn lines(mut self, lines: u8) -> Self {
        self.kind.lines = lines;
        self
    }

    /// Where its lines lie in the node.
    #[must_use]
    pub fn text_align(mut self, align: TextAlign) -> Self {
        self.kind.align = align;
        self
    }

    /// It is read out when it changes, to those who have pages read to them.
    #[must_use]
    pub fn said(mut self) -> Self {
        self.kind.said = true;
        self
    }
}

impl<A> Node<A, Button> {
    fn weighing(mut self, weight: Weight) -> Self {
        self.kind.weight = weight;
        self
    }

    /// What most people want to press here.
    #[must_use]
    pub fn primary(self) -> Self {
        self.weighing(Weight::Primary)
    }

    /// Something at the side.
    #[must_use]
    pub fn quiet(self) -> Self {
        self.weighing(Weight::Quiet)
    }

    /// What cannot be taken back.
    #[must_use]
    pub fn danger(self) -> Self {
        self.weighing(Weight::Danger)
    }

    /// With a symbol, as in [`icon`].
    #[must_use]
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.kind.icon = Some(name.into());
        self
    }

    /// Only the symbol is drawn. The label is what the button is called, and
    /// the hint under the pointer.
    #[must_use]
    pub fn bare(mut self) -> Self {
        self.kind.bare = true;
        self
    }
}

impl<A> Node<A, TextField> {
    /// Takes so many characters, 1024 at most.
    #[must_use]
    pub fn most(mut self, most: u16) -> Self {
        self.kind.most = most;
        self
    }

    /// With a symbol in front, as in [`icon`].
    #[must_use]
    pub fn icon(mut self, name: impl Into<String>) -> Self {
        self.kind.icon = Some(name.into());
        self
    }

    /// With a button that empties it.
    #[must_use]
    pub fn clear(mut self) -> Self {
        self.kind.clear = true;
        self
    }

    /// What it means that this is in the field now.
    #[must_use]
    pub fn on_typed(self, act: impl Fn(String) -> A + 'static) -> Self {
        self.hearing(|typed, _| *typed = Some(Box::new(act)))
    }

    /// What it means that Enter was pressed with this in the field.
    #[must_use]
    pub fn on_enter(self, act: impl Fn(String) -> A + 'static) -> Self {
        self.hearing(|_, entered| *entered = Some(Box::new(act)))
    }

    fn hearing(mut self, set: impl FnOnce(&mut OfText<A>, &mut OfText<A>)) -> Self {
        let (mut typed, mut entered) = match self.handler.take() {
            Some(Handler::Field { typed, entered }) => (typed, entered),
            _ => (None, None),
        };
        set(&mut typed, &mut entered);
        self.meaning(Handler::Field { typed, entered })
    }
}

type OfText<A> = Option<Box<dyn Fn(String) -> A>>;

impl<A> Node<A, Slider> {
    /// It stands only at so many of these from its beginning, and at its end.
    #[must_use]
    pub fn step(mut self, step: f32) -> Self {
        self.kind.step = step;
        self
    }
}

impl<A> Node<A, Progress> {
    /// A ring around what lies in the same [`stack`], an avatar for example.
    #[must_use]
    pub fn ring(mut self) -> Self {
        self.kind.shape = Shape::Ring;
        self
    }
}
