//! What holds others: rows, columns, stacks, scrolls and scenes.

use std::sync::Arc;

use lurq::{
    components::{Column, Row, ScrollHorizontal, ScrollVertical, Stack},
    layout::{Alignment, scrollbar::ScrollBarStyle},
    node::{Element as Built, color::Color, padding::Padding},
};
use parties_plugin_api::page::{Axis, Node, Scroll, Style};

use super::{
    bar::{Bar, BarProps},
    board::PageBoard,
    look::Dressed,
    node::{Drawing, NodeProps, NodeView, id_of},
    place::{Line, Pile, Placed, Stand, above, in_stack, justify, stand_alone},
    scene::{Inside, Within},
};
use crate::components::{
    control::{Role, Said},
    surface::scrollbar,
};

/// It is not seen.
const NOTHING: Color = Color::new(0, 0, 0, 0);

pub(super) fn padding(style: &Style) -> Padding {
    let sides = style.padding;
    Padding {
        top: sides.top.into(),
        right: sides.right.into(),
        bottom: sides.bottom.into(),
        left: sides.left.into(),
        ..Padding::default()
    }
}

/// What lies in the node, each as a component of its own.
fn within<'a>(
    of: &'a Drawing<'_>,
    stand: impl Fn(&Node) -> Stand + 'a,
) -> impl Iterator<Item = (&'a Node, Arc<str>, Built)> + 'a {
    of.node.children.iter().filter_map(move |index| {
        let (key, child) = (of.seen.shown.key_at(*index)?, of.seen.shown.at(*index)?);
        let props = NodeProps {
            board: of.board.clone(),
            key: Arc::clone(&key),
            stand: stand(child),
            within: of.within.clone(),
        };
        let built = Built::component_keyed::<NodeView>(Arc::clone(&key), props).id(id_of(&key));
        Some((child, key, built))
    })
}

/// Whether [`things`] has what is in the scene in another order than the page.
pub(super) fn is_out_of_order(board: &PageBoard, scene: &str) -> bool {
    let shown = board.board().shown();
    let Some((_, node)) = shown.node(scene) else {
        return false;
    };
    let things = node.children.iter().filter_map(|at| shown.at(*at));
    !things.map(above).is_sorted()
}

/// What lies in the scene with this key, and is drawn in this order: what is above
/// others after them, and of two that are as high the one the page has later.
pub(super) fn things(board: &PageBoard, scene: &str, within: &Within) -> Vec<Built> {
    let shown = board.board().shown();
    let Some((_, node)) = shown.node(scene) else {
        return Vec::new();
    };
    let children = node.children.iter();
    let children = children.filter_map(|at| Some((shown.key_at(*at)?, shown.at(*at)?)));
    let mut children: Vec<_> = children.collect();
    children.sort_by_key(|(_, child)| above(child));
    let things = children.into_iter().map(|(key, child)| {
        let props = NodeProps {
            board: board.clone(),
            key: Arc::clone(&key),
            stand: stand_alone(child),
            within: within.clone(),
        };
        let id = id_of(&key);
        Built::component_keyed::<NodeView>(key, props).id(id)
    });
    things.collect()
}

/// What lies in a line, each in a box of its own as [`Line`] says.
fn in_line<'a>(of: &'a Drawing<'_>, line: &'a Line) -> impl Iterator<Item = Built> + 'a {
    within(of, |_| line.stand()).map(|(child, key, built)| {
        let (sides, aligned) = line.box_of(child);
        let key = format!("box {key}");
        match line.axis() {
            Axis::Horizontal => Row::new()
                .key(key)
                .align_items(aligned)
                .overflow_visible()
                .sized(sides)
                .child(built)
                .into(),
            Axis::Vertical => Column::new()
                .key(key)
                .align_items(aligned)
                .overflow_visible()
                .sized(sides)
                .child(built)
                .into(),
        }
    })
}

/// What reads a page out takes what holds others as one thing of this name.
macro_rules! grouped {
    ($place:expr, $of:expr) => {
        match $of.seen.name() {
            Some(name) => $place.role(Role::Group).called(name),
            None => $place,
        }
    };
}

fn is_round(of: &Drawing<'_>) -> bool {
    of.node.style.radius > 0.0
}

/// Whether nothing would be drawn of the node itself. In something that is turned the
/// toolkit cuts nothing by such a one, and a scroll that is one is as large in a picture
/// as what is seen of its content just then.
fn is_bare(of: &Drawing<'_>) -> bool {
    of.look.fill.is_none() && of.look.border.is_none()
}

/// A shadow and a ring may leave what holds them, but not the corners of
/// something that is round.
macro_rules! open_or_round {
    ($place:expr, $of:expr) => {
        if is_round($of) && is_bare($of) {
            $place.background(NOTHING).clip()
        } else if is_round($of) {
            $place.clip()
        } else {
            $place.overflow_visible()
        }
    };
}

/// `place`, which is called what the page calls its node.
pub(super) fn called(place: Stack, of: &Drawing<'_>) -> Built {
    grouped!(open_or_round!(place, of), of).into()
}

pub(super) fn row(of: &Drawing<'_>) -> Built {
    let line = Line::of(&of.node.style, Axis::Horizontal, of.hugs);
    let place = lined_row(of, &line).sized(of.sides).dressed(of);
    grouped!(open_or_round!(place, of), of).into()
}

pub(super) fn column(of: &Drawing<'_>) -> Built {
    let line = Line::of(&of.node.style, Axis::Vertical, of.hugs);
    let place = lined_column(of, &line).sized(of.sides).dressed(of);
    grouped!(open_or_round!(place, of), of).into()
}

fn lined_row(of: &Drawing<'_>, line: &Line) -> Row {
    Row::new()
        .spacing(of.node.style.gap)
        .padding_custom(padding(&of.node.style))
        .align_items(Alignment::Stretch)
        .justify(justify(of.node.style.justify))
        .with_children(in_line(of, line))
}

fn lined_column(of: &Drawing<'_>, line: &Line) -> Column {
    Column::new()
        .spacing(of.node.style.gap)
        .padding_custom(padding(&of.node.style))
        .align_items(Alignment::Stretch)
        .justify(justify(of.node.style.justify))
        .with_children(in_line(of, line))
}

pub(super) fn stack(of: &Drawing<'_>) -> Built {
    let pile = Pile::of(&of.seen.shown.page, of.node, of.hugs);
    let children = within(of, |child| pile.stand(child));
    let place = Stack::new()
        .padding_custom(padding(&of.node.style))
        .stack_align(in_stack(&of.node.style))
        .sized(of.sides)
        .dressed(of)
        .with_children(children.map(|(_, _, built)| built));
    called(place, of)
}

/// What it holds is a row or a column as any other, and ends at its frame.
pub(super) fn scroll(view: &NodeView, of: &Drawing<'_>, scroll: Scroll) -> Built {
    let line = Line::of(&of.node.style, scroll.axis, of.hugs);
    let style = scrollbar(&of.paint);
    let inside = match &of.within {
        Within::Thing(inside) => Some(inside),
        Within::Page(_) | Within::Scene(..) => None,
    };
    let rail = inside.map(|inside| (inside, view.rail(scroll.axis)));
    let bar = rail.as_ref().map(|(inside, rail)| {
        let props = BarProps {
            board: of.board.clone(),
            inside: Inside::clone(inside),
            rail: Arc::clone(rail),
            style: style.clone(),
            padding: (of.node.style.padding.left, of.node.style.padding.top),
        };
        Built::component_keyed::<Bar>("bar", props)
    });
    // Its own is not drawn in a scene, where it is not under the pointer.
    macro_rules! scrolled {
        ($all:expr, $place:ident) => {{
            let all = $all.overflow_visible().with_children(bar);
            let place = match &rail {
                Some((_, rail)) => $place::new(all.ref_element(rail.content.clone()))
                    .scrollbar(ScrollBarStyle::hidden())
                    .with_scroll_state(rail.state.clone())
                    .ref_element(view.place()),
                None => $place::new(all).scrollbar(style),
            };
            let place = place.sized(of.sides).dressed(of);
            if rail.is_some() && is_bare(of) {
                place.background(NOTHING).into()
            } else {
                place.into()
            }
        }};
    }
    match scroll.axis {
        Axis::Horizontal => scrolled!(lined_row(of, &line), ScrollHorizontal),
        Axis::Vertical => scrolled!(lined_column(of, &line), ScrollVertical),
    }
}
