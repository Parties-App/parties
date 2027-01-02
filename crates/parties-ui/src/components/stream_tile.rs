//! The tile of a stream in the strip under the ones that are watched
//! ([`super::stream_strip`]): its still, what it is, who shares it, and
//! whether it is watched.
//!
//! Under the pointer and the keyboard it has the buttons for the stream
//! ([`buttons`]): "Watch" and "Add", "Stop watching" where the stream is
//! watched, with "Watch" before it where a page has the room of it on the canvas,
//! "Bring it back" where it is in a window of its own. A press beside
//! them does nothing, for one that missed "Add" must not put the other
//! streams away. While nothing is on the canvas there is nothing to put away,
//! and the whole tile is "Watch".
//!
//! A finger brings the buttons with a tap on the tile, which presses none of
//! them, and presses with the next ([`ShellModel::open`]). Which presses
//! count is said in [`crate::view_model::watched`].

use std::sync::{Mutex, PoisonError};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, Timeout},
        events::MouseEvent,
    },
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
    view_model::{
        CardSide, ShellModel, set_if_changed,
        watched::{Opened, STAYS_OPEN},
    },
};

mod buttons;

use buttons::{Act, Stands, giving_way};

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
    /// The page of an activity has the room there is on the canvas.
    WithoutRoom,
    InItsOwnWindow,
}

/// The places of a tile and of its buttons, and what the strip follows of
/// it. The strip keeps them, always those of its stream, so that no two of
/// them differ.
#[derive(Clone)]
pub(super) struct Kept {
    pub(super) tile: ElementRef,
    /// "Watch", "Stop watching" and "Bring it back" are one button.
    pub(super) button: ElementRef,
    /// "Add", and "Stop watching" where the first is "Watch".
    pub(super) second: ElementRef,
    /// The pointer is on the tile, whether or not it went there.
    pub(super) hovered: Signal<bool>,
}

impl Kept {
    pub(super) fn new() -> Self {
        Self {
            tile: ElementRef::new(),
            button: ElementRef::new(),
            second: ElementRef::new(),
            hovered: Signal::new(false),
        }
    }

    /// Whether the keyboard is on one of the buttons.
    pub(super) fn has_focus(&self) -> bool {
        self.button.focus_signal().get_untracked() || self.second.focus_signal().get_untracked()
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
    /// Closes the tile that a tap opened.
    closes: Timeout,
    /// The button the ring of the keyboard was on at the last render.
    ringed: Mutex<Option<Act>>,
}

impl Component for StreamTile {
    type Props = StreamTileProps;

    fn create(ctx: &mut Ctx) -> Self {
        let StreamTileProps { model, stream, .. } = ctx.props::<StreamTileProps>();
        let (model, own) = (model.clone(), (stream.owner, stream.source));
        Self {
            closes: ctx.create_timeout(STAYS_OPEN, move || {
                model.close_opened(|open| open == Opened::Tile(own));
            }),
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
        let own = (stream.owner, stream.source);
        let id = stream_id(own);
        let on_show = *shown != Shown::No;
        let act = match shown {
            Shown::No | Shown::WithoutRoom => Act::Watch,
            Shown::Here => Act::Stop,
            Shown::InItsOwnWindow => Act::Return,
        };
        let second = match shown {
            Shown::No if props.beside_others => Some(Act::Add),
            Shown::WithoutRoom => Some(Act::Stop),
            _ => None,
        };
        let ringed = self.follow_the_keyboard(ctx, kept, act, second);
        // Each is read whatever the others say, for each to bring a render.
        let (hovered, opened) = (
            kept.hovered.get(),
            model.opened() == Some(Opened::Tile(own)),
        );
        let pointed_at = !model.waits_for_a_move() && hovered;
        let offered = pointed_at || opened || ringed.is_some();
        let full = msg::strip_full(MAX_WATCHED);
        let refused = (*shown == Shown::No && !props.has_room_on_canvas).then_some(&*full);
        // Nothing would be put away: the whole tile is "Watch".
        let anywhere = !on_show && !props.beside_others && refused.is_none();

        let tile = Row::new()
            .id(id.clone())
            .width(FILL)
            .height(FILL)
            .rounded(RADIUS_MENU)
            .clip()
            .background(tokens.well.fill);
        let mut tile = follow_the_pointer(tile, &props)
            .opens_card_as(model, stream.owner, CardSide::Tile, kept.tile.clone())
            .called(&stream_words(
                &props.owner.name,
                props.stream.source,
                props.is_self,
            ));
        if on_show {
            tile = tile.class("on-show");
        }
        if anywhere {
            tile = tile
                .cursor(CursorIcon::Pointer)
                .pressable()
                .on_click(press(&props, act));
        } else {
            tile = tile.on_click(self.opens(&props));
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
            Shown::Here | Shown::WithoutRoom => {
                Some(("watching", Icon::Watching, msg::strip_watching()))
            }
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
        if let Some(second) = second {
            buttons = buttons.child(self.button(
                &tokens,
                &props,
                (second, &kept.second),
                Stands {
                    refused: (second == Act::Add && !props.has_room).then_some(&*full),
                    seen: offered,
                    ringed: ringed == Some(second),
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
    /// The answer to a tap beside the buttons, or on a tile that shows none:
    /// the tile stays open for a while. A pointer that hovers has the buttons
    /// already.
    fn opens(&self, props: &StreamTileProps) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        let StreamTileProps { model, kept, .. } = props.clone();
        let own = Opened::Tile((props.stream.owner, props.stream.source));
        let closes = self.closes.clone();
        move |event: MouseEvent| {
            if model.tap_opens(&event, kept.hovered.get_untracked()) {
                model.open(own, &kept.tile);
                closes.restart();
            }
        }
    }

    /// The button of the tile the ring of the keyboard is on. The whole tile
    /// comes into view with a button the ring comes to, and when the second goes
    /// from under it, it goes to the other button.
    fn follow_the_keyboard(
        &self,
        ctx: &Ctx,
        kept: &Kept,
        act: Act,
        second: Option<Act>,
    ) -> Option<Act> {
        let (button, on_second) = (kept.button.focus_visible(), kept.second.focus_visible());
        if on_second && second.is_none() {
            ctx.focus_visible(&kept.button);
        }
        let now = match (button, on_second) {
            (_, true) if second.is_some() => second,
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
        let (name, is_first) = match act {
            Act::Add => ("add", false),
            Act::Stop if props.shown == Shown::WithoutRoom => ("stop", false),
            _ => ("button", true),
        };
        let mut button = buttons::button(tokens, props, act, stands)
            .id(format!("{id}-{name}"))
            .ref_element(place.clone())
            .focus_entry(props.is_entry && is_first);
        if stands.refused.is_none() {
            button = button.on_click(press(props, act));
        }
        button.hinted(stands.refused.unwrap_or_default(), stands.refused.is_some())
    }
}

/// Follows on `tile` whether the pointer points at it. The toolkit says that
/// it entered after it said that it moved, and also where the tile came under
/// it.
fn follow_the_pointer(tile: Row, props: &StreamTileProps) -> Row {
    let [over, moves, off] = std::array::from_fn(|_| props.kept.hovered.clone());
    let [entered, moved] = std::array::from_fn(|_| props.model.clone());
    tile.on_mouse_enter(move || set_if_changed(&over, entered.pointer_hovers()))
        .on_mouse_move(move |event: MouseEvent| {
            set_if_changed(&moves, moved.pointer_moved(&event));
        })
        .on_mouse_leave(move || set_if_changed(&off, false))
}

/// The answer to a press of what does `act`.
fn press(props: &StreamTileProps, act: Act) -> impl Fn(MouseEvent) + Send + Sync + use<> {
    let stream = (props.stream.owner, props.stream.source);
    props.model.changes_watching(act.command(stream))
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

/// What a screen reader calls the tile of `stream` or its picture on the
/// canvas. `is_self` for one of the user.
pub(super) fn stream_words(owner: &str, source: StreamSource, is_self: bool) -> String {
    match (is_self, source == StreamSource::Camera) {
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
