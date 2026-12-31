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
    /// In a line along this axis.
    Line(Axis),
    /// In a box of its own in such a line, which has its length already.
    Boxed(Axis),
    /// On top of others, or alone in the place of the page.
    Stack(InStack),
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
    /// It is shorter than what is in it where its row has no room for that.
    gives_way: bool,
}

/// What holds a node lays it out by this: when it is another, that is drawn
/// anew as well.
pub(super) fn asked_of_holder(node: &Node) -> [[Length; 2]; 2] {
    AXES.map(|line| AXES.map(|axis| length(node, axis, line)))
}

/// How long `node` wants to be along `axis`. A divider and a bar have nothing in
/// them: without a length of its own a divider goes across the line it is in
/// from one end to the other, and a bar from left to right.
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
        (Element::Progress(progress), _) if progress.shape != Shape::Bar => own,
        (Element::Progress(_), Axis::Horizontal) => Length::Share(1.0),
        (Element::Progress(_), Axis::Vertical) => Length::Pixels(BAR),
        _ => own,
    }
}

pub(super) const fn across(axis: Axis) -> Axis {
    match axis {
        Axis::Horizontal => Axis::Vertical,
        Axis::Vertical => Axis::Horizontal,
    }
}

/// The sides of `node`, which stands so.
pub(super) fn sides(node: &Node, stand: Stand) -> Sides {
    let side = |axis| match stand {
        Stand::Line(line) => in_line(length(node, axis, line), axis == line),
        // The box has the length of the line, and the node fills it.
        Stand::Boxed(line) if axis == line => match length(node, axis, line) {
            Length::Share(share) if share > 0.0 => Side::Whole,
            own => in_line(own, false),
        },
        Stand::Boxed(line) => in_line(length(node, axis, line), false),
        Stand::Stack(stand) if stand.whole[usize::from(axis == Axis::Vertical)] => Side::Whole,
        Stand::Stack(_) => in_line(length(node, axis, Axis::Vertical), false),
    };
    Sides {
        width: side(Axis::Horizontal),
        height: side(Axis::Vertical),
        waits: matches!(stand, Stand::Stack(InStack { waits: true, .. })),
        gives_way: stand == Stand::Line(Axis::Horizontal) && gives_way(node),
    }
}

fn in_line(length: Length, is_along: bool) -> Side {
    match length {
        Length::Pixels(pixels) => Side::Pixels(pixels),
        // Nobody gets anything of what is left over for a share of 0.
        Length::Share(share) if share <= 0.0 => Side::Pixels(0.0),
        Length::Share(share) if is_along => Side::Share(share),
        // Across, the line stretches it.
        Length::Share(_) | Length::Content => Side::Own,
    }
}

const fn is_share(length: Length) -> bool {
    matches!(length, Length::Share(share) if share > 0.0)
}

/// Whether `node`, in a row, is as wide as the words in it. They are cut or wrap
/// where there is no room for them, and do not push others out of the row.
fn gives_way(node: &Node) -> bool {
    let has_words = matches!(
        node.element,
        Element::Text(_) | Element::Link(_) | Element::Row | Element::Column | Element::Stack
    );
    has_words && node.style.width == Length::Content
}

/// How what lies in a line stands across it.
pub(super) struct Line {
    pub axis: Axis,
    pub align: Alignment,
    /// Some want the whole across, others where the page aligns them: then
    /// the line stretches all, and those others lie in a box each.
    boxes: Option<Justified>,
}

impl Line {
    pub fn of(page: &Page, node: &Node, axis: Axis) -> Self {
        let align = alignment(node.style.align);
        let mut children = children_of(page, node);
        let stretches = children.any(|child| is_share(length(child, across(axis), axis)));
        let boxes = (stretches && align != Alignment::Stretch).then(|| justified(align));
        Self {
            axis,
            align: if boxes.is_some() {
                Alignment::Stretch
            } else {
                align
            },
            boxes,
        }
    }

    /// How `child` stands in it; and if in a box, how it is aligned there.
    pub fn stand(&self, child: &Node) -> (Stand, Option<Justified>) {
        let is_whole = is_share(length(child, across(self.axis), self.axis));
        match self.boxes {
            Some(aligned) if !is_whole => (Stand::Boxed(self.axis), Some(aligned)),
            _ => (Stand::Line(self.axis), None),
        }
    }
}

/// The box `child` lies in, in a line along `axis`.
pub(super) fn boxed_sides(child: &Node, axis: Axis) -> Sides {
    let along = in_line(length(child, axis, axis), true);
    // Of pixels and of nothing it has the length of what is in it.
    let along = match along {
        Side::Share(_) => along,
        _ => Side::Own,
    };
    let (width, height) = match axis {
        Axis::Horizontal => (along, Side::Own),
        Axis::Vertical => (Side::Own, along),
    };
    Sides {
        width,
        height,
        waits: false,
        gives_way: axis == Axis::Horizontal && gives_way(child),
    }
}

/// How the root stands in the place of the page.
pub(super) fn stand_of_root(root: &Node) -> Stand {
    let whole = AXES.map(|axis| is_share(length(root, axis, Axis::Vertical)));
    Stand::Stack(InStack {
        whole,
        waits: false,
    })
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
    pub fn of(page: &Page, node: &Node) -> Self {
        let is_stretched = node.style.align == Align::Stretch;
        let has_length = AXES.map(|axis| length(node, axis, Axis::Vertical) != Length::Content);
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

/// Whether something in a stack is to be as long as that.
fn asks_for_all(child: &Node, axis: Axis, is_stretched: bool) -> bool {
    match length(child, axis, Axis::Vertical) {
        Length::Content => is_stretched && axis == Axis::Horizontal,
        own => is_share(own),
    }
}

pub(super) fn children_of<'a>(page: &'a Page, node: &'a Node) -> impl Iterator<Item = &'a Node> {
    (node.children.iter()).filter_map(|child| page.nodes().get(*child as usize))
}

pub(super) const fn alignment(align: Align) -> Alignment {
    match align {
        Align::Start => Alignment::Start,
        Align::Center => Alignment::Center,
        Align::End => Alignment::End,
        Align::Stretch => Alignment::Stretch,
    }
}

const fn justified(align: Alignment) -> Justified {
    match align {
        Alignment::Start | Alignment::Stretch => Justified::Start,
        Alignment::Center => Justified::Center,
        Alignment::End => Justified::End,
    }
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
                // What has a share of its line is stretched across it whatever
                // its size there, but never past the most it may have.
                self = match (sides.width, share) {
                    (Side::Pixels(width), None) => self.width(width),
                    (Side::Pixels(width), Some(_)) => self.min_width(width).max_width(width),
                    (Side::Whole, _) => self.width(FILL),
                    (Side::Own | Side::Share(_), _) => self,
                };
                self = match (sides.height, share) {
                    (Side::Pixels(height), None) => self.height(height),
                    (Side::Pixels(height), Some(_)) => self.min_height(height).max_height(height),
                    (Side::Whole, _) => self.height(FILL),
                    (Side::Own | Side::Share(_), _) => self,
                };
                if share.is_none() {
                    // Of the toolkit's own accord a text gives way, its height
                    // too, and one that was given a length.
                    self = self.flex_shrink(if sides.gives_way { 1.0 } else { 0.0 });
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
