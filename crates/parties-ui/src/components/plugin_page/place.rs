//! Where a node is and how large: the lengths of a page in the measures of the
//! toolkit.
//!
//! A row, a column and the content of a scroll lay out along one axis what lies
//! in them. There a share is a share of what the others leave, and without a
//! bound to that (a column that is as high as what is in it, a scroll) it is as
//! long as what is in it. Across, any share is the whole. In a stack that is so
//! for both sides.

use lurq::{
    components::{Button, Column, Rect, Row, ScrollHorizontal, ScrollVertical, Stack, Text},
    layout::{
        Alignment, StackAlignment,
        layout_kind::{Justify as Justified, SizeBounds},
    },
};
use parties_plugin_api::page::{Align, Axis, Element, Justify, Length, Node, Page, Shape, Style};

use crate::components::surface::FILL;

/// Height of a bar whose node says none.
const BAR: f32 = 3.0;

/// What a node lies in, as far as it has to know that to lie there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stand {
    Line(InLine),
    /// On top of others, or alone in the place of the page.
    Stack(InStack),
}

/// How something lies in a row, a column or the content of a scroll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct InLine {
    axis: Axis,
    /// The line is only as long as what is in it: a share of that is the length
    /// of what asks for it.
    hugs: bool,
    /// What has no length across is as long as the line.
    stretches: bool,
}

impl InLine {
    /// How long `node` wants to be along `axis`, and gets where it lies.
    fn length(self, node: &Node, axis: Axis) -> Length {
        let own = length(node, axis, self.axis);
        if self.hugs && axis == self.axis && is_share(own) {
            return Length::Content;
        }
        own
    }

    /// Whether `node` has all of `axis` from the line: across it, for a share or
    /// for nothing in a line that stretches it.
    fn gives_whole(self, node: &Node, axis: Axis) -> bool {
        axis != self.axis
            && match self.length(node, axis) {
                Length::Content => self.stretches,
                own => is_share(own),
            }
    }
}

/// How something lies in a stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct InStack {
    /// It is as wide and as high as the stack.
    whole: [bool; 2],
    /// The others make the stack as large as it is, so it is laid out after
    /// them.
    waits: bool,
}

/// How long a side of something is laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Side {
    /// As long as what is in it, or as what holds it makes it.
    Own,
    Pixels(f32),
    /// All of what holds it.
    Whole,
    /// Part of what is left of a line.
    Share(f32),
}

/// Both sides, and how they are said to the toolkit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sides {
    pub width: Side,
    pub height: Side,
    /// Laid out only once the others made the stack as large as it is.
    waits: bool,
    /// It is shorter than what is in it where its row has no room for that: those
    /// with the lowest number first.
    gives_way: Option<i32>,
    /// The toolkit is told that it gives no way. Of its own accord a text does,
    /// its height too, and one that was given a length. And what is told so
    /// follows a line that stretches it, also with a length of its own.
    is_rigid: bool,
    /// By the axes: the line gives it the whole across, which is then the most it
    /// has there.
    spans: [bool; 2],
    /// The least width and height of what has no length in pixels.
    least: [Option<f32>; 2],
}

impl Sides {
    /// It is this wide where nothing makes it wider, for its node says nothing of
    /// that.
    pub fn otherwise_wide(mut self, width: f32) -> Self {
        self.is_rigid |= otherwise(&mut self.width, width);
        self
    }

    /// The same for its height.
    pub fn otherwise_high(mut self, height: f32) -> Self {
        self.is_rigid |= otherwise(&mut self.height, height);
        self
    }

    /// None of them is shorter than this, whatever the page says.
    pub fn at_least(mut self, width: f32, height: f32) -> Self {
        // A line can be shorter than that.
        self.spans = [false; 2];
        let sides = [(&mut self.width, width), (&mut self.height, height)];
        self.least = sides.map(|(side, least)| match side {
            Side::Pixels(pixels) => {
                *pixels = pixels.max(least);
                None
            }
            Side::Own | Side::Whole | Side::Share(_) => (least > 0.0).then_some(least),
        });
        self
    }
}

/// Gives `side` this length if it has none, and says whether it did.
fn otherwise(side: &mut Side, length: f32) -> bool {
    let is_open = *side == Side::Own;
    if is_open {
        *side = Side::Pixels(length);
    }
    is_open
}

/// What holds a node lays it out by this, and a scene puts it above others by it:
/// when it is another, what holds it is drawn anew as well.
pub(super) fn asked_of_holder(node: &Node) -> ([[Length; 2]; 2], i16) {
    let lengths = AXES.map(|line| AXES.map(|axis| length(node, axis, line)));
    (lengths, above(node))
}

/// What is above others in a scene hides them.
pub(super) fn above(node: &Node) -> i16 {
    node.style.place.map_or(0, |place| place.above)
}

/// How long `node` wants to be along `axis`. A divider and a bar have nothing in
/// them: without a length of its own a divider goes across the line it is in
/// from one end to the other, and a bar from left to right. So do a field, which
/// must not be longer with each letter, and a slider.
pub(super) fn length(node: &Node, axis: Axis, line: Axis) -> Length {
    let own = match axis {
        Axis::Horizontal => node.style.width,
        Axis::Vertical => node.style.height,
    };
    if own != Length::Content {
        return own;
    }
    let is_across = axis != line;
    match (&node.element, axis) {
        (Element::Divider, _) if is_across => Length::Share(1.0),
        (Element::Divider, _) => Length::Pixels(1.0),
        (Element::TextField(_) | Element::Slider(_), Axis::Horizontal) => Length::Share(1.0),
        (Element::Progress(progress), _) if progress.shape != Shape::Bar => own,
        (Element::Progress(_), Axis::Horizontal) => Length::Share(1.0),
        (Element::Progress(_), Axis::Vertical) => Length::Pixels(BAR),
        _ => own,
    }
}

/// The sides of `node`, which stands so.
pub(super) fn sides(node: &Node, stand: Stand) -> Sides {
    let side = |axis| match stand {
        // Its box has the share of the line, and it all of the box.
        Stand::Line(line) if axis == line.axis && is_share(line.length(node, axis)) => Side::Whole,
        Stand::Line(line) => own_side(line.length(node, axis)),
        Stand::Stack(stand) if stand.whole[usize::from(axis == Axis::Vertical)] => Side::Whole,
        Stand::Stack(_) => own_side(length(node, axis, Axis::Vertical)),
    };
    Sides {
        width: side(Axis::Horizontal),
        height: side(Axis::Vertical),
        waits: matches!(stand, Stand::Stack(InStack { waits: true, .. })),
        gives_way: match stand {
            Stand::Line(line) => gives_way(node, line),
            Stand::Stack(_) => None,
        },
        is_rigid: matches!(node.element, Element::Text(_) | Element::Clock(_)),
        spans: AXES.map(|axis| match stand {
            Stand::Line(line) => line.gives_whole(node, axis),
            Stand::Stack(_) => false,
        }),
        least: [None; 2],
    }
}

fn own_side(length: Length) -> Side {
    match length {
        Length::Pixels(pixels) => Side::Pixels(pixels),
        // Nobody gets anything of what is left over for a share of 0.
        Length::Share(share) if share <= 0.0 => Side::Pixels(0.0),
        // What holds it makes it as long as it is itself.
        Length::Share(_) | Length::Content => Side::Own,
    }
}

const fn is_share(length: Length) -> bool {
    matches!(length, Length::Share(share) if share > 0.0)
}

/// By the axes: whether `node` is as long as what is in it, and nothing makes it
/// longer afterwards.
pub(super) fn hugs(node: &Node, stand: Stand) -> [bool; 2] {
    AXES.map(|axis| match stand {
        Stand::Line(line) => {
            let is_stretched = axis != line.axis && line.stretches;
            line.length(node, axis) == Length::Content && !is_stretched
        }
        Stand::Stack(stand) => {
            let is_whole = stand.whole[usize::from(axis == Axis::Vertical)];
            let own = length(node, axis, Axis::Vertical);
            !is_whole && (own == Length::Content || is_share(own))
        }
    })
}

/// Whether `node`, in a row, is as wide as the words in it. They are cut or wrap
/// where there is no room for them, and do not push others out of the row. A
/// link gives way last, for what it leads to has to stay to be read.
fn gives_way(node: &Node, line: InLine) -> Option<i32> {
    let order = match node.element {
        Element::Text(_) | Element::Row | Element::Column | Element::Stack | Element::Toggle(_) => {
            0
        }
        Element::Link(_) => 1,
        _ => return None,
    };
    let is_open = line.axis == Axis::Horizontal && line.length(node, line.axis) == Length::Content;
    is_open.then_some(order)
}

/// How what lies in a line stands in it. The toolkit knows one alignment across
/// for a whole line, and here each has its own: so each lies in a box, a line
/// along the same axis that holds nothing else. The line stretches the box, and
/// the box aligns what is in it and changes no length. All have one, for then
/// what comes or goes beside something, or changes, leaves it what it was, and
/// so a press, the focus and the pointer on it.
pub(super) struct Line {
    within: InLine,
    aligned: Alignment,
}

impl Line {
    /// The line in something of this style that [`hugs`] so.
    pub fn of(style: &Style, axis: Axis, hugs: [bool; 2]) -> Self {
        let aligned = match style.align {
            // What has a length begins where the line does.
            Align::Start | Align::Stretch => Alignment::Start,
            Align::Center => Alignment::Center,
            Align::End => Alignment::End,
        };
        let within = InLine {
            axis,
            hugs: hugs[usize::from(axis == Axis::Vertical)],
            stretches: style.align == Align::Stretch,
        };
        Self { within, aligned }
    }

    pub const fn axis(&self) -> Axis {
        self.within.axis
    }

    pub const fn stand(&self) -> Stand {
        Stand::Line(self.within)
    }

    /// The box of `child`: its sides, and how it aligns that.
    pub fn box_of(&self, child: &Node) -> (Sides, Alignment) {
        let line = self.within;
        let aligned = if AXES.into_iter().any(|axis| line.gives_whole(child, axis)) {
            Alignment::Stretch
        } else {
            self.aligned
        };
        let along = match line.length(child, line.axis) {
            Length::Share(share) if share > 0.0 => Side::Share(share),
            _ => Side::Own,
        };
        let (width, height) = match line.axis {
            Axis::Horizontal => (along, Side::Own),
            Axis::Vertical => (Side::Own, along),
        };
        let sides = Sides {
            width,
            height,
            waits: false,
            gives_way: gives_way(child, line),
            is_rigid: false,
            spans: [false; 2],
            least: [None; 2],
        };
        (sides, aligned)
    }
}

/// How the root stands in the place of the page, and what lies directly in a scene
/// in that.
pub(super) fn stand_alone(node: &Node) -> Stand {
    let whole = AXES.map(|axis| is_share(length(node, axis, Axis::Vertical)));
    Stand::Stack(InStack {
        whole,
        waits: false,
    })
}

pub(super) fn is_ring(node: &Node) -> bool {
    matches!(&node.element, Element::Progress(progress) if progress.shape == Shape::Ring)
}

/// The sides of something that has the size `own`, a picture or a scene: a side the
/// page leaves open is as long as it is there, or follows from the other one.
pub(super) fn proportioned(sides: Sides, (width, height): (f32, f32)) -> Sides {
    let by = |other: f32, side: f32, of: f32| if of > 0.0 { other * side / of } else { 0.0 };
    let (wide, high) = match (sides.width, sides.height) {
        (Side::Own, Side::Pixels(said)) => (by(said, width, height), said),
        (Side::Pixels(said), Side::Own) => (said, by(said, height, width)),
        // The other is as long as what holds it makes it.
        _ => (width, height),
    };
    sides.otherwise_wide(wide).otherwise_high(high)
}

const AXES: [Axis; 2] = [Axis::Horizontal, Axis::Vertical];

/// How what lies in a stack stands there. What asks for a share of a stack that
/// is as large as what is in it waits for the others; when all of them ask,
/// each is as large as what is in it.
pub(super) struct Pile {
    /// By the axes: what asks is as long as the stack.
    has_length: [bool; 2],
    /// By the axes: the others make the stack as long as it is.
    has_others: [bool; 2],
    is_stretched: bool,
}

impl Pile {
    pub fn of(page: &Page, node: &Node, hugs: [bool; 2]) -> Self {
        let is_stretched = node.style.align == Align::Stretch;
        let has_length = AXES.map(|axis| {
            let hugs = hugs[usize::from(axis == Axis::Vertical)];
            !hugs && length(node, axis, Axis::Vertical) != Length::Content
        });
        let has_others = AXES.map(|axis| {
            children_of(page, node).any(|child| !asks_for_all(child, axis, is_stretched))
        });
        Self {
            has_length,
            has_others,
            is_stretched,
        }
    }

    pub fn stand(&self, child: &Node) -> Stand {
        let mut stand = InStack {
            whole: [false; 2],
            waits: false,
        };
        for (at, axis) in AXES.into_iter().enumerate() {
            let asks = asks_for_all(child, axis, self.is_stretched);
            stand.whole[at] = asks && (self.has_length[at] || self.has_others[at]);
            stand.waits |= stand.whole[at] && !self.has_length[at];
        }
        Stand::Stack(stand)
    }
}

/// Whether something in a stack is to be as long as that. A ring is around what
/// lies there.
fn asks_for_all(child: &Node, axis: Axis, is_stretched: bool) -> bool {
    match length(child, axis, Axis::Vertical) {
        Length::Content => is_ring(child) || (is_stretched && axis == Axis::Horizontal),
        own => is_share(own),
    }
}

fn children_of<'a>(page: &'a Page, node: &'a Node) -> impl Iterator<Item = &'a Node> {
    (node.children.iter()).filter_map(|child| page.nodes().get(*child as usize))
}

pub(super) const fn justify(justify: Justify) -> Justified {
    match justify {
        Justify::Start => Justified::Start,
        Justify::Center => Justified::Center,
        Justify::End => Justified::End,
        Justify::Between => Justified::SpaceBetween,
    }
}

/// Where a stack puts what is smaller than itself: `align` says from left to
/// right, `justify` from top to bottom, as in a column.
pub(super) const fn in_stack(style: &Style) -> StackAlignment {
    match (style.justify, style.align) {
        (Justify::Start | Justify::Between, Align::Start | Align::Stretch) => {
            StackAlignment::TopStart
        }
        (Justify::Start | Justify::Between, Align::Center) => StackAlignment::TopCenter,
        (Justify::Start | Justify::Between, Align::End) => StackAlignment::TopEnd,
        (Justify::Center, Align::Start | Align::Stretch) => StackAlignment::CenterStart,
        (Justify::Center, Align::Center) => StackAlignment::Center,
        (Justify::Center, Align::End) => StackAlignment::CenterEnd,
        (Justify::End, Align::Start | Align::Stretch) => StackAlignment::BottomStart,
        (Justify::End, Align::Center) => StackAlignment::BottomCenter,
        (Justify::End, Align::End) => StackAlignment::BottomEnd,
    }
}

/// What the builders of the toolkit take from this module. A trait, because
/// they share their methods by name only.
pub(super) trait Placed: Sized {
    fn sized(self, sides: Sides) -> Self;
}

macro_rules! placed {
    ($($builder:ty),* $(,)?) => {$(
        impl Placed for $builder {
            fn sized(mut self, sides: Sides) -> Self {
                let share = [sides.width, sides.height].into_iter().find_map(|side| match side {
                    Side::Share(share) => Some(share),
                    _ => None,
                });
                if let Some(share) = share {
                    self = self.flex(share);
                }
                let [wide, high] = sides.spans;
                self = match sides.width {
                    Side::Pixels(width) if wide => self.width(width).max_width(FILL),
                    Side::Pixels(width) => self.width(width),
                    Side::Whole => self.width(FILL),
                    Side::Own | Side::Share(_) => self,
                };
                self = match sides.height {
                    Side::Pixels(height) if high => self.height(height).max_height(FILL),
                    Side::Pixels(height) => self.height(height),
                    Side::Whole => self.height(FILL),
                    Side::Own | Side::Share(_) => self,
                };
                let [width, height] = sides.least;
                if let Some(width) = width {
                    self = self.min_width(width);
                }
                if let Some(height) = height {
                    self = self.min_height(height);
                }
                if let Some(order) = sides.gives_way {
                    self = self.flex_shrink(1.0).shrink_order(order);
                } else if sides.is_rigid {
                    self = self.flex_shrink(0.0);
                }
                if sides.waits {
                    self = self.drop_outside(SizeBounds::new());
                }
                self
            }
        }
    )*};
}

placed!(
    Button,
    Column,
    Rect,
    Row,
    ScrollHorizontal,
    ScrollVertical,
    Stack,
    Text
);
