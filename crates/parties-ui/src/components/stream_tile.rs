//! The tile of a stream in the strip under the ones that are watched
//! ([`super::stream_strip`]): its still, what it is, who shares it, and
//! whether it is watched.
//!
//! Under the pointer and the keyboard it has the buttons for the stream
//! ([`buttons`]): "Watch" and "Add", "Stop watching" where the stream is
//! watched, "Bring it back" where it is in a window of its own. A press beside
//! them does nothing, for one that missed "Add" must not put the other
//! streams away. While nothing is on the canvas there is nothing to put away,
//! and the whole tile is "Watch".

use std::sync::{Mutex, PoisonError};

use lurq::{
    app::{component::Component, ctx::Ctx, events::MouseEvent},
    components::{Row, Stack},
    core::{ElementRef, Signal},
    layout::{Alignment, layout_kind::Justify},
    node::{CursorIcon, Element, color::Color, padding::Padding},
};

use super::{
    avatar::{AvatarLook, avatar},
    card_place::OpensCard,
    control::{Named, Said},
    icon::{Icon, icon},
    room_stage::{badge, camera_badge, live_badge},
    stream_still::stream_still,
    stream_strip::{STREAM, STRIP},
    surface::{FILL, surfaced},
    tokens,
};
use crate::{
    model::{MAX_WATCHED, RoomActivity, RoomMember, RoomStream, StreamName, StreamSource},
    msg,
    theme::{
        Animated, Enter, Exit, Surface, TextRole, Tokens,
        motion::stroke,
        tokens::{RADIUS_CHIP, RADIUS_MENU},
        typography::{fixed, text},
    },
    view_model::{CardSide, ShellModel, set_if_changed},
};

mod buttons;

use buttons::{Act, OnePress, Stands, giving_way};

/// How far the chips and the plate stand from the edge of the tile.
const INSET: f32 = 8.0;
/// The plate with who shares.
const PLATE: f32 = 26.0;
/// The words and the buttons in the middle.
const MIDDLE: f32 = 28.0;

/// The id of the tile of a stream: `strip-stream-4-screen`.
pub(super) fn stream_id((owner, source): StreamName) -> String {
    format!("strip-stream-{}-{}", owner.0, source.slug())
}

/// Whether the stream of a tile is watched, and where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    No,
    Here,
    InItsOwnWindow,
}

/// The places of a tile and of its buttons, which the strip keeps: always
/// those of its stream, so that no two of them differ.
#[derive(Clone)]
pub(super) struct Kept {
    pub(super) tile: ElementRef,
    /// "Watch", "Stop watching" and "Bring it back" are one button.
    pub(super) button: ElementRef,
    pub(super) add: ElementRef,
}

impl Kept {
    pub(super) fn new() -> Self {
        Self {
            tile: ElementRef::new(),
            button: ElementRef::new(),
            add: ElementRef::new(),
        }
    }

    /// Whether the keyboard is on one of the buttons.
    pub(super) fn has_focus(&self) -> bool {
        self.button.focus_signal().get_untracked() || self.add.focus_signal().get_untracked()
    }
}

impl PartialEq for Kept {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct StreamTileProps {
    pub(super) model: ShellModel,
    pub(super) stream: RoomStream,
    pub(super) owner: RoomMember,
    pub(super) is_self: bool,
    pub(super) shown: Shown,
    /// Streams are on the canvas: "Add" puts this one beside them, and only
    /// the buttons answer a press.
    pub(super) beside_others: bool,
    /// Whether one more can be watched beside all the others, and beside
    /// those in windows of their own alone.
    pub(super) has_room: bool,
    pub(super) has_room_on_canvas: bool,
    /// The keyboard enters the strip here.
    pub(super) is_entry: bool,
    pub(super) kept: Kept,
}

pub(super) struct StreamTile {
    hovered: Signal<bool>,
    one_press: OnePress,
    /// The button the ring of the keyboard was on at the last render.
    ringed: Mutex<Option<Act>>,
}

impl Component for StreamTile {
    type Props = StreamTileProps;

    fn create(ctx: &mut Ctx) -> Self {
        Self {
            hovered: ctx.signal(false),
            one_press: OnePress::new(ctx),
            ringed: Mutex::default(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let props = ctx.props::<StreamTileProps>().clone();
        let StreamTileProps {
            model,
            stream,
            shown,
            kept,
            ..
        } = &props;
        let id = stream_id((stream.owner, stream.source));
        let on_show = *shown != Shown::No;
        let act = match shown {
            Shown::No => Act::Watch,
            Shown::Here => Act::Stop,
            Shown::InItsOwnWindow => Act::Return,
        };
        let can_add = !on_show && props.beside_others;
        let ringed = self.follow_the_keyboard(ctx, kept, act, can_add);
        let offered = self.hovered.get() || ringed.is_some();
        let full = msg::strip_full(MAX_WATCHED);
        let refused = (act == Act::Watch && !props.has_room_on_canvas).then_some(&*full);
        // Nothing would be put away: the whole tile is "Watch".
        let anywhere = !on_show && !props.beside_others && refused.is_none();

        let hovers = |to: bool| {
            let (hovered, one_press) = (self.hovered.clone(), self.one_press.clone());
            move || {
                if !to {
                    one_press.is_over();
                }
                set_if_changed(&hovered, to);
            }
        };
        let mut tile = Row::new()
            .id(id.clone())
            .width(FILL)
            .height(FILL)
            .rounded(RADIUS_MENU)
            .clip()
            .background(tokens.well.fill)
            .on_mouse_enter(hovers(true))
            .on_mouse_leave(hovers(false))
            .opens_card_as(model, stream.owner, CardSide::Tile, kept.tile.clone())
            .called(&name(&props));
        if on_show {
            tile = tile.class("on-show");
        }
        if anywhere {
            tile = tile
                .cursor(CursorIcon::Pointer)
                .pressable()
                .on_click(self.press(&props, act));
        }

        let mut layers = Stack::new().width(FILL).height(FILL).keeps_leaving();
        if let Some(still) = stream_still("strip", stream) {
            layers = layers.child(still);
        }
        if on_show || offered {
            layers = layers.child(
                Row::new()
                    .id(format!("{id}-scrim"))
                    .absolute(0.0, 0.0, FILL, FILL)
                    .background(tokens.scrim)
                    .entering(tokens.motion, Enter::Fade)
                    .leaving(tokens.motion, Exit::Fade),
            );
        }
        layers = layers.child(chips(&tokens, stream));
        let words = match shown {
            _ if offered => None,
            Shown::No => None,
            Shown::Here => Some(("watching", Icon::Watching, msg::strip_watching())),
            Shown::InItsOwnWindow => Some(("own-window", Icon::PopOut, msg::strip_own_window())),
        };
        if let Some((what, glyph, words)) = words {
            layers = layers.child(
                middle(format!("{id}-{what}-place"))
                    .pointer_events_none()
                    .entering(tokens.motion, Enter::Fade)
                    .leaving(tokens.motion, Exit::Fade)
                    .child(on_show_chip(&tokens, glyph, words).id(format!("{id}-{what}"))),
            );
        }

        let mut buttons = middle(format!("{id}-buttons")).child(self.button(
            &tokens,
            &props,
            (act, &kept.button),
            Stands {
                refused,
                seen: offered,
                ringed: ringed == Some(act),
            },
        ));
        if can_add {
            buttons = buttons.child(self.button(
                &tokens,
                &props,
                (Act::Add, &kept.add),
                Stands {
                    refused: (!props.has_room).then_some(&*full),
                    seen: offered,
                    ringed: ringed == Some(Act::Add),
                },
            ));
        }
        if !offered || anywhere {
            buttons = buttons.pointer_events_none();
        }
        let edge = if on_show {
            tokens.control_lit.border
        } else if offered {
            tokens.control_hover.border
        } else {
            tokens.block.border
        };
        tile.child(
            layers
                .child(buttons)
                .child(plate(&tokens, &id, &props.owner, props.is_self))
                .child(edge_of(&id, edge)),
        )
    }
}

impl StreamTile {
    /// The button of the tile the ring of the keyboard is on. The whole tile
    /// comes into view with a button the ring comes to, and when "Add" goes
    /// from under it, it goes to the other button.
    fn follow_the_keyboard(&self, ctx: &Ctx, kept: &Kept, act: Act, can_add: bool) -> Option<Act> {
        let (button, add) = (kept.button.focus_visible(), kept.add.focus_visible());
        if add && !can_add {
            ctx.focus_visible(&kept.button);
        }
        let now = match (button, add) {
            (_, true) if can_add => Some(Act::Add),
            (false, false) => None,
            _ => Some(act),
        };
        let mut ringed = self.ringed.lock().unwrap_or_else(PoisonError::into_inner);
        if core::mem::replace(&mut *ringed, now) != now && now.is_some() {
            ctx.scroll_into_view(&kept.tile);
        }
        now
    }

    /// The button that does `act`, at `place`.
    fn button(
        &self,
        tokens: &Tokens,
        props: &StreamTileProps,
        (act, place): (Act, &ElementRef),
        stands: Stands<'_>,
    ) -> Element {
        let id = stream_id((props.stream.owner, props.stream.source));
        let is_add = act == Act::Add;
        let mut button = buttons::button(tokens, props, act, stands)
            .id(format!("{id}-{}", if is_add { "add" } else { "button" }))
            .ref_element(place.clone())
            .focus_entry(props.is_entry && !is_add);
        if stands.refused.is_none() {
            button = button.on_click(self.press(props, act));
        }
        button.hinted(stands.refused.unwrap_or_default(), stands.refused.is_some())
    }

    /// The answer to a press of what does `act`, and to none that follows it
    /// at once.
    fn press(
        &self,
        props: &StreamTileProps,
        act: Act,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        let stream = (props.stream.owner, props.stream.source);
        let (model, one_press) = (props.model.clone(), self.one_press.clone());
        let (command, shown) = (act.command(stream), props.shown);
        move |event: MouseEvent| {
            if !one_press.takes(shown) {
                event.stop_propagation();
                return;
            }
            if act == Act::Stop && event.from_keyboard {
                model.leaves_by_key(stream);
            }
            model.command(command.clone())(event);
        }
    }
}

/// The middle of the tile, for the words and the buttons there.
fn middle(key: String) -> Row {
    Row::new()
        .key(key)
        .absolute(INSET, 0.0, STREAM - 2.0 * INSET, FILL)
        .spacing(8.0)
        .align_items(Alignment::Center)
        .justify(Justify::Center)
}

/// What a screen reader calls the tile.
fn name(props: &StreamTileProps) -> String {
    let (owner, camera) = (
        &props.owner.name,
        props.stream.source == StreamSource::Camera,
    );
    match (props.is_self, camera) {
        (true, true) => msg::room_your_camera().to_owned(),
        (true, false) => msg::control_strip_your_screen().to_owned(),
        (false, true) => msg::control_strip_camera(owner),
        (false, false) => msg::control_strip_screen(owner),
    }
}

/// What the stream is, at the top left.
fn chips(tokens: &Tokens, stream: &RoomStream) -> Row {
    let chips = Row::new()
        .absolute(INSET, INSET, STREAM - 2.0 * INSET, FILL)
        .align_items(Alignment::Start)
        .spacing(6.0)
        .pointer_events_none();
    if stream.source == StreamSource::Camera {
        return chips.child(camera_badge(tokens));
    }
    let screen = icon(Icon::Screen, 13.0, tokens.text_secondary);
    chips
        .child(live_badge(tokens))
        .child(badge(tokens.overlay_chip, screen))
}

/// That the stream is on show, in words.
fn on_show_chip(tokens: &Tokens, glyph: Icon, words: &str) -> Row {
    surfaced!(
        Row::new()
            .height(MIDDLE)
            .max_width(STREAM - 2.0 * INSET)
            .padding_horizontal(10.0)
            .spacing(6.0)
            .align_items(Alignment::Center),
        Surface {
            fill: tokens.overlay_chip.fill,
            border: tokens.control_lit.border,
            radius: RADIUS_CHIP,
        }
    )
    .child(giving_way(glyph, tokens.accent))
    .child(text(TextRole::Label, tokens.accent_text, words))
}

/// Who shares the stream and what they do, at the bottom left. The name
/// gives way, and nothing beside it.
fn plate(tokens: &Tokens, id: &str, owner: &RoomMember, is_self: bool) -> Row {
    let speaking = owner.activity == RoomActivity::Speaking;
    let mut plate = surfaced!(
        Row::new()
            .id(format!("{id}-plate"))
            .height(PLATE)
            .padding_custom(Padding::new().left(4.0).right(8.0))
            .spacing(6.0)
            .align_items(Alignment::Center)
            .flex_shrink(1.0),
        Surface {
            radius: RADIUS_CHIP,
            ..tokens.overlay_chip
        }
    )
    .child(avatar(
        tokens,
        &owner.avatar,
        AvatarLook::plain(18.0).speaking(speaking),
    ))
    .child(text(TextRole::Label, tokens.text, &owner.name).id(format!("{id}-name")));
    if is_self {
        plate = plate.child(fixed(
            TextRole::Caption,
            tokens.text_muted,
            msg::common_you(),
        ));
    }
    let sign = match owner.activity {
        RoomActivity::Speaking => Some((Icon::Speaking, tokens.accent, "speaking")),
        RoomActivity::Muted => Some((Icon::MicOff, tokens.text_muted, "muted")),
        RoomActivity::Deafened => Some((Icon::SpeakerOff, tokens.text_muted, "deafened")),
        RoomActivity::Listening | RoomActivity::SharingScreen => None,
    };
    if let Some((glyph, color, what)) = sign {
        plate = plate.child(icon(glyph, 14.0, color).id(format!("{id}-{what}")));
    }
    // As wide as it may be: the plate in it is as wide as what it says.
    Row::new()
        .absolute(INSET, STRIP - INSET - PLATE, STREAM - 2.0 * INSET, PLATE)
        .pointer_events_none()
        .child(plate)
}

/// The edge of the tile, over the picture that fills it.
fn edge_of(id: &str, edge: Color) -> Row {
    Row::new()
        .id(format!("{id}-edge"))
        .absolute(0.0, 0.0, FILL, FILL)
        .pointer_events_none()
        .rounded(RADIUS_MENU)
        .border_inside(1.0, edge)
        .transition(stroke())
}
