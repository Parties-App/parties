//! A field of a page, which looks and is written in as those of the client.

use std::sync::Arc;

use lurq::{
    app::{
        ctx::{Ctx, Overlay, Placement},
        events::{EditCommand, MouseEvent, TextInputEvent},
    },
    components::{Button, Row, TextInput},
    layout::{Alignment, text_style::TextAlign},
    node::{Element as Built, HitTestBehavior, padding::Padding},
};
use parties_plugin_api::page::{Length, Style, TextField};

use super::{
    board::PageBoard,
    controls::{Change, FieldNote, FieldParts, Typed, change, has_phrase, put_in},
    holders::padding,
    look::Dressed,
    node::{Drawing, NodeView, id_of},
    on_screen::Beside,
    place::Placed,
    symbols::symbol,
    used::{LEAST_TOUCH, focused},
};
use crate::{
    components::{
        control::{Role, Said},
        icon::{Icon, icon},
        icon_button, on_enter,
        surface::FILL,
    },
    msg,
    theme::{
        TextRole,
        tokens::{RADIUS_CHIP, RADIUS_CONTROL},
        typography::paragraph,
    },
};

/// Height of a field whose node says none.
const FIELD: f32 = 40.0;
/// Width of one in what is only as wide as what is in it.
const WIDE: f32 = 220.0;
/// No field is narrower, whatever the page says.
const NARROWEST: f32 = 96.0;
const PADDING: f32 = 12.0;
const GAP: f32 = 8.0;
const SIGN: f32 = 15.0;
const CLEAR_SIGN: f32 = 12.0;

/// Of what says that a recovery phrase was told to nobody.
const NOTE_PADDING: f32 = 10.0;
const NOTE_GAP: f32 = 7.0;
const NOTE_SIGN: f32 = 13.0;
const NOTE_LEAST: f32 = 180.0;
/// Between it and the field, and between it and the edge of the page.
const NOTE_OFF: f32 = 6.0;

pub(super) fn field(
    view: &NodeView,
    ctx: &Ctx,
    of: &Drawing<'_>,
    field: &TextField,
    parts: &FieldParts,
) -> Built {
    let is_touch = of.board.touch();
    let surface = of.paint.field;
    let style = &of.node.style;
    let mut sides = of.sides;
    if of.hugs[0] {
        sides = sides.otherwise_wide(WIDE);
    }
    if style.height == Length::Content {
        sides = sides.otherwise_high(if is_touch { LEAST_TOUCH } else { FIELD });
    }
    let mut place = Row::new()
        .ref_element(view.place())
        .align_items(Alignment::Center)
        .spacing(if style.gap > 0.0 { style.gap } else { GAP })
        .background(surface.fill)
        .border_inside(1.0, surface.border)
        .rounded(RADIUS_CONTROL)
        .sized(sides.at_least(NARROWEST, of.least()))
        .dressed(of);
    place = if has_own_padding(style) {
        place.padding_horizontal(PADDING)
    } else {
        place.padding_custom(padding(style))
    };
    let quiet = of.paint.text_muted;
    let sign = field.icon.as_deref().and_then(symbol);
    place = place
        .with_children(sign.map(|sign| icon(sign, SIGN, quiet)))
        .child(written_in(view, of, field, parts));
    let can_be_emptied = field.clear && parts.text.with(|text| !text.is_empty());
    if can_be_emptied {
        place = place.child(empties(ctx, of, parts).key("clear"));
    }
    if let Some(says) = parts.note.get().filter(|_| of.is_seen)
        && let Some((note, probe)) = note(view, of, says)
    {
        place = place.child(note).with_children(probe);
    }
    place.into()
}

/// The client's, where the page says nothing.
fn has_own_padding(style: &Style) -> bool {
    style.padding == Default::default()
}

fn written_in(
    view: &NodeView,
    of: &Drawing<'_>,
    field: &TextField,
    parts: &FieldParts,
) -> TextInput {
    let label = of.seen.text();
    let ink = of.paint.ink(&of.node.style, of.paint.text);
    let (board, key) = (of.board.clone(), Arc::clone(of.key));
    let (entering, entered) = (board.clone(), Arc::clone(&key));
    let (edits, most) = (parts.edits.clone(), field.most);
    let (chooses, comes) = (parts.edits.clone(), focused(view, of, true));
    let focus_of = of.board.clone();
    let input = (of.letters)
        .input(TextRole::Body, ink, of.paint.text_muted, parts.text.clone())
        .controller(parts.edits.clone())
        // Every node begins with another word, so this is never one of them.
        .id(format!("in {}-field", id_of(of.key)))
        .called(of.seen.name().unwrap_or(label))
        .placeholder(label)
        .text_align(TextAlign::Start)
        .caret_color(of.paint.accent)
        .selection_color(of.paint.accent_line)
        .flex(1.0)
        .height(FILL)
        .on_focus(move || {
            let chosen = focus_of.board().focus.chosen_before();
            comes();
            // What is written in it by now may have no such place.
            if let Some(chosen) = chosen {
                let anchor = chosen.anchor.unwrap_or(chosen.caret);
                let _ = chooses.select(anchor, chosen.caret);
            }
        })
        .on_blur(focused(view, of, false))
        .on_input(move |event: TextInputEvent| {
            let chosen = edits.selection().ok().map(|chosen| chosen.range());
            writes(&board, &key, &event, chosen, most).map(|part| edits.replace_selection(&part));
        });
    on_enter(input, &parts.edits.element_ref(), move || {
        entering.entered(&entered);
    })
}

/// What the person does to the text of a field, before it is done. What is to be
/// put in instead, if it cannot be as it is.
fn writes(
    board: &PageBoard,
    key: &Arc<str>,
    event: &TextInputEvent,
    chosen: Option<std::ops::Range<usize>>,
    most: u16,
) -> Option<String> {
    let (old, new) = (event.old_value(), event.new_value());
    let command = event.keyboard.edit_command();
    let is_taken_back = matches!(command, Some(EditCommand::Undo | EditCommand::Redo));
    let chosen = chosen.filter(|_| !is_taken_back);
    let change = change(&old, chosen.clone(), new, most);
    if change != Change::Whole {
        event.prevent_default();
    }
    match change {
        Change::Whole => {
            let put = chosen.and_then(|chosen| put_in(&old, chosen, new));
            board.typed(
                key,
                &Typed {
                    text: new,
                    is_phrase: put.is_some_and(|(_, put)| has_phrase(put)),
                    is_new: put.is_some_and(|(left, _)| left == 0),
                    is_taken_back,
                },
            );
            None
        }
        Change::Part(part) => Some(part),
        Change::None => None,
        Change::NoPhrase => {
            board.refused_phrase(key);
            None
        }
    }
}

/// The button that empties the field. Tab does not stop at it: the keyboard has
/// keys for that.
fn empties(ctx: &Ctx, of: &Drawing<'_>, parts: &FieldParts) -> Button {
    let side = of.least();
    let (board, key) = (of.board.clone(), Arc::clone(of.key));
    let (focus, field) = (ctx.focus_handle(), parts.edits.element_ref());
    icon_button(
        &of.paint,
        Icon::Close,
        CLEAR_SIGN,
        of.paint.text_muted,
        (side, side),
        RADIUS_CHIP,
        of.paint.control_hover.fill,
    )
    .class("clear")
    .flex_shrink(0.0)
    .tab_stop(false)
    .called(msg::control_clear_field())
    .on_click(move |event: MouseEvent| {
        event.stop_propagation();
        board.emptied(&key);
        focus.focus(&field);
    })
}

/// Why nobody is told what is in the field. It lies over the page, for it is not
/// a part of that, and what it says is never dimmed.
fn note(view: &NodeView, of: &Drawing<'_>, says: FieldNote) -> Option<(Overlay, Option<Built>)> {
    let page = &of.board.board().place;
    let tokens = of.paint.full;
    let menu = tokens.menu.opaque();
    let most = (page.width() - 2.0 * NOTE_OFF).max(NOTE_LEAST);
    let style = &of.node.style;
    let within = if has_own_padding(style) {
        (PADDING, 0.0)
    } else {
        (style.padding.left, style.padding.top)
    };
    let beside = Beside::of(view, of, within)?;
    let wide = beside.width.clamp(NOTE_LEAST, most);
    let words = match says {
        FieldNote::HeldBack => msg::plugin_field_phrase(),
        FieldNote::NoRoom => msg::plugin_field_phrase_no_room(),
    };
    let note = Row::new()
        .class("phrase-note")
        .role(Role::Alert)
        .called(words)
        .width(wide)
        .padding_custom(Padding::all(NOTE_PADDING))
        .spacing(NOTE_GAP)
        .align_items(Alignment::Start)
        .background(menu.fill_top)
        .border_inside(1.0, menu.border_top)
        .rounded(RADIUS_CHIP)
        .child(icon(Icon::Warning, NOTE_SIGN, tokens.danger_icon))
        .child(paragraph(TextRole::Caption, tokens.danger_label, words).flex(1.0));
    let note = Overlay::new(note)
        .placement(Placement::BottomStart)
        .offset(0.0, NOTE_OFF)
        .within_inset(page.clone(), NOTE_OFF, NOTE_OFF, NOTE_OFF, NOTE_OFF)
        .hit_test(HitTestBehavior::None);
    Some(beside.put(note))
}
