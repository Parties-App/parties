//! What holds others: rows, columns, stacks and scrolls.

use std::sync::Arc;

use lurq::{
    components::{Column, Row, ScrollHorizontal, ScrollVertical, Stack},
    layout::Alignment,
    node::{Element as Built, padding::Padding},
};
use parties_plugin_api::page::{Axis, Node, Scroll, Style};

use super::{
    look::Dressed,
    node::{Drawing, NodeProps, NodeView, id_of},
    place::{Line, Pile, Placed, Stand, boxed_sides, in_stack, justify},
};
use crate::components::{
    control::{Role, Said},
    surface::scrollbar,
};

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
        };
        let built = Built::component_keyed::<NodeView>(Arc::clone(&key), props).id(id_of(&key));
        Some((child, key, built))
    })
}

fn line_of(of: &Drawing<'_>, axis: Axis) -> Line {
    Line::of(&of.seen.shown.page, of.node, axis)
}

/// What lies in a line, in a box of its own where [`Line`] says so.
fn in_line<'a>(of: &'a Drawing<'_>, line: &'a Line) -> impl Iterator<Item = Built> + 'a {
    within(of, |child| line.stand(child).0).map(|(child, key, built)| {
        let Some(aligned) = line.stand(child).1 else {
            return built;
        };
        let sides = boxed_sides(child, line.axis);
        let key = format!("box {key}");
        // The box runs across the line, so what is in it stands along that.
        match line.axis {
            Axis::Horizontal => Column::new()
                .key(key)
                .align_items(Alignment::Stretch)
                .justify(aligned)
                .overflow_visible()
                .sized(sides)
                .child(built)
                .into(),
            Axis::Vertical => Row::new()
                .key(key)
                .align_items(Alignment::Stretch)
                .justify(aligned)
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

/// A shadow and a ring may leave what holds them, but not the corners of
/// something that is round.
macro_rules! open_or_round {
    ($place:expr, $of:expr) => {
        if $of.node.style.radius > 0.0 {
            $place.clip()
        } else {
            $place.overflow_visible()
        }
    };
}

pub(super) fn row(of: &Drawing<'_>) -> Built {
    let line = line_of(of, Axis::Horizontal);
    let place = lined_row(of, &line).sized(of.sides).dressed(&of.look);
    grouped!(open_or_round!(place, of), of).into()
}

pub(super) fn column(of: &Drawing<'_>) -> Built {
    let line = line_of(of, Axis::Vertical);
    let place = lined_column(of, &line).sized(of.sides).dressed(&of.look);
    grouped!(open_or_round!(place, of), of).into()
}

fn lined_row(of: &Drawing<'_>, line: &Line) -> Row {
    Row::new()
        .spacing(of.node.style.gap)
        .padding_custom(padding(&of.node.style))
        .align_items(line.align)
        .justify(justify(of.node.style.justify))
        .with_children(in_line(of, line))
}

fn lined_column(of: &Drawing<'_>, line: &Line) -> Column {
    Column::new()
        .spacing(of.node.style.gap)
        .padding_custom(padding(&of.node.style))
        .align_items(line.align)
        .justify(justify(of.node.style.justify))
        .with_children(in_line(of, line))
}

pub(super) fn stack(of: &Drawing<'_>) -> Built {
    let pile = Pile::of(&of.seen.shown.page, of.node);
    let children = within(of, |child| pile.stand(child));
    let place = Stack::new()
        .padding_custom(padding(&of.node.style))
        .stack_align(in_stack(&of.node.style))
        .sized(of.sides)
        .dressed(&of.look)
        .with_children(children.map(|(_, _, built)| built));
    grouped!(open_or_round!(place, of), of).into()
}

/// What it holds is a row or a column as any other, and ends at its frame.
pub(super) fn scroll(of: &Drawing<'_>, scroll: Scroll) -> Built {
    let line = line_of(of, scroll.axis);
    let bar = scrollbar(of.tokens);
    match scroll.axis {
        Axis::Horizontal => {
            let all = lined_row(of, &line).overflow_visible();
            let place = ScrollHorizontal::new(all).scrollbar(bar);
            place.sized(of.sides).dressed(&of.look).into()
        }
        Axis::Vertical => {
            let all = lined_column(of, &line).overflow_visible();
            let place = ScrollVertical::new(all).scrollbar(bar);
            place.sized(of.sides).dressed(&of.look).into()
        }
    }
}
