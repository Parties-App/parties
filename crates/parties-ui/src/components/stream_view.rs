//! A stream that is watched, in its cell of the canvas
//! ([`super::stream_canvas`]) or on the whole screen: its picture, with who
//! shares it and its format at the top left, the diagnostics card at the top
//! right ([`super::diagnostics`]) and a bar of controls along the bottom.
//!
//! All of that is of this one stream. In a cell every element is named after
//! it (`stream-bar-4-screen`), so no two cells share a name; on the whole
//! screen, where there is one, the names are bare (`stream-bar`).
//!
//! The picture is the live picture of the stream while it has one
//! ([`stream_picture`]), else the preview picture the room has of it. A stream
//! that cannot be shown right now says why in one quiet line where its
//! picture would be ([`StreamView::problem`]).
//!
//! A stream is watched as it is sent: the bar has no choice of quality.
//!
//! When the one who shares the screen on show has a camera on as well, the
//! camera is a small picture in a corner of the stream ([`camera`]):
//! it can be dragged, goes to the nearest corner when it is let go, and a
//! button of the bar puts it away and brings it back.
//!
//! Who shares the stream and the bar of controls come and go. In the window
//! (`windowed`) they are there while the pointer is over the picture, or
//! the keyboard in the bar. The diagnostics card, the small picture of the
//! camera and the line that says why there is no picture stay.
//!
//! On the whole screen ([`StreamFullscreen`]) the stream is all the window
//! draws: no title bar, no lists, no strip. What lies on the
//! picture (who shares it, the bar of controls) fades in when the pointer
//! moves and fades out [`FULLSCREEN_BAR_LINGER`] after it stopped, and the
//! pointer of the mouse is hidden with it; Escape and the button of the
//! bar go back into the window.
//!
//! A double click on the picture leads onto the whole screen, and back.
//!
//! In the middle of the bar, as high as the bar, is the *cursor parking
//! slot*. A pointer that comes to rest in it ([`PARKING_REST`]) is hidden,
//! and so is everything on the picture, without the long wait; it all comes
//! back when the pointer leaves the slot. A pointer on its way from one end
//! of the bar to the other goes through it and parks nowhere. The slot
//! reaches down to the edge of the screen, so a pointer thrown there lands
//! in it.

use lurq::{
    components::{Column, Rect, Row, Spacer, Stack, Video},
    layout::{
        Alignment,
        layout_kind::{Justify, ShrinkLimit},
    },
    node::{CursorIcon, Element, HitTestBehavior},
};

pub(crate) use self::control_bar::bar_button;
pub(crate) use self::fullscreen::StreamFullscreen;
pub use self::fullscreen::{FULLSCREEN_BAR_LINGER, PARKING_REST};
pub(super) use self::windowed::{Resting, StreamInWindow, StreamInWindowProps};
use self::{
    camera::camera_layer,
    control_bar::control_bar,
    fullscreen::{Parking, SLOT_WIDTH, parking_slot},
    holding::Holding,
    windowed::{InWindow, stand_ins},
};
use super::{
    avatar::{AvatarLook, avatar},
    diagnostics::CARD_LEAST,
    stream_still::stream_still,
    surface::{FILL, surfaced},
};
use crate::{
    commands::Command,
    model::{RoomMember, RoomStream, StreamName, StreamView},
    msg,
    theme::{
        Animated, Enter, Exit, Surface, TextRole, Tokens,
        tokens::{RADIUS_CHIP, RADIUS_CONTROL, RADIUS_MENU},
        typography::{fixed, paragraph, text},
    },
    view_model::ShellModel,
};

mod camera;
mod control_bar;
mod fullscreen;
mod holding;
mod windowed;

/// Distance of the overlays from the edge of the picture.
const INSET: f32 = 12.0;
/// Height of the chip at the top left and of the bar along the bottom.
const CHIP: f32 = 34.0;
/// The width the chip of who shares keeps beside a diagnostics card of
/// two columns: where the picture has less, the card has one column.
const CHIP_ROOM: f32 = 240.0;
const BAR: f32 = 46.0;
/// The least picture the bar lies on: with its first and its last button.
const BAR_LEAST: (f32, f32) = (2.0 * INSET + 124.0, 2.0 * INSET + BAR);
/// The widest the line gets that says why a stream has no picture, and
/// the room it keeps to the edges of the picture.
const PROBLEM_WIDTH: f32 = 440.0;
const PROBLEM_INSET: f32 = 24.0;
/// The picture of a stream in its box: the live picture while the stream
/// has one ([`ShellModel::stream_surface`]), which shows whatever frame
/// its owner drew into it last, else the still the room has of the stream
/// ([`RoomStream::preview`]): the preview picture its owner sends for
/// those who do not watch. A stream may have its picture in two places at
/// once: `place` begins the name of each.
///
/// One rule sizes the live picture wherever it is drawn, on a tile of the
/// room as in the stream view: the whole picture, as large as fits the
/// box, in its middle, with what the box is filled with around it. Nothing
/// of a shared window is cut off, whatever the shape of the box; a picture
/// in the proportions of its box fills it.
///
/// The still follows the other rule, in both places: it fills its box and
/// is never squeezed ([`super::stream_still`]).
///
/// The live picture is lurq's `Video` node: the toolkit draws the main
/// window again when the picture has a frame it has not drawn, and takes the
/// pixels the surface holds then. Nothing is built again for a frame there;
/// the window of a popped-out stream has to ask (`pop_out::PopOutPicture`).
pub(crate) fn stream_picture(
    model: &ShellModel,
    place: &str,
    stream: &RoomStream,
) -> Option<Element> {
    let slug = stream.source.slug();
    if let Some(live) = model.stream_surface(stream.owner, stream.source) {
        return Some(
            Video::new(live)
                .contain()
                .id(format!("{place}-live-{}-{slug}", stream.owner.0))
                .width(FILL)
                .height(FILL)
                .into(),
        );
    }
    stream_still(place, stream)
}

/// Where a stream is drawn: what follows the pointer and the keyboard there.
#[derive(Clone, Copy)]
enum Place<'a> {
    /// The cell of this stream.
    Window(&'a InWindow, StreamName),
    Screen(&'a Parking),
}

impl<'a> Place<'a> {
    const fn holding(self) -> &'a Holding {
        match self {
            Self::Window(window, _) => &window.holding,
            Self::Screen(parking) => &parking.holding,
        }
    }

    /// The name of the element `what` here.
    fn id(self, what: &str) -> String {
        match self {
            Self::Window(_, stream) => cell_id(what, stream),
            Self::Screen(_) => what.to_owned(),
        }
    }

    const fn is_screen(self) -> bool {
        matches!(self, Self::Screen(_))
    }
}

/// The name of the element `what` in the cell of a stream.
pub(super) fn cell_id(what: &str, (owner, source): StreamName) -> String {
    format!("{what}-{}-{}", owner.0, source.slug())
}

/// The stream itself with everything that lies on it. Without `overlays`
/// the chip of who shares it and the bar of controls are left out: they
/// come and go with the pointer, and fade as they do.
/// The diagnostics card stays while it is open: it was asked for. On the
/// whole screen the bar has the cursor parking slot in its middle. `size` is the size
/// of the picture: what lies on it fits itself in.
fn picture(
    tokens: &Tokens,
    model: &ShellModel,
    stream: &RoomStream,
    owner: Option<&RoomMember>,
    view: &StreamView,
    (overlays, place, size): (bool, Place<'_>, (f32, f32)),
) -> Stack {
    let motion = tokens.motion;
    let on_screen = place.is_screen();
    let mut stack = surfaced!(
        Stack::new().id(place.id("stream-view")).clip(),
        Surface {
            // On the whole screen the picture reaches the corners.
            radius: if on_screen { 0.0 } else { RADIUS_MENU },
            ..tokens.well
        }
    );
    // On the whole screen the pointer is hidden with the bar. What stays on
    // the picture and has a pointer of its own hides it too.
    let hidden = on_screen && !overlays;
    if hidden {
        stack = stack.cursor(CursorIcon::None);
    }
    if view.problem.is_empty() {
        // The whole picture, as on a tile: a shared screen is not cropped.
        let begins = if on_screen { "full" } else { "stream" };
        if let Some(picture) = stream_picture(model, begins, stream) {
            stack = stack.child(picture);
        }
    } else {
        // No picture can be made right now: what the surface holds is the
        // last one from before, and is not shown as if it were live.
        stack = stack.child(problem(tokens, &place.id("stream-problem"), &view.problem));
    }
    stack = stack.child(double_click_area(model, view.name(), place));
    // One layer over the picture holds everything that lies on it, so that
    // no overlay covers another's buttons: the chip and the diagnostics card
    // along the top, the bar along the bottom. Where nothing lies the
    // pointer is on the picture: only what holds something takes it.
    //
    // What comes and goes has a place of its own that stays (a stack as
    // large as what it holds): the one that fades out and the one that
    // fades in lie in it over each other, and nothing beside them moves.
    let mut chip_place = Stack::new()
        .hit_test(HitTestBehavior::ContentOnly)
        .keeps_leaving()
        .flex_shrink(1.0);
    if overlays {
        chip_place = chip_place.child(
            owner_chip(tokens, stream, owner, &place.id("stream-view-owner"))
                .key("stream-owner-chip")
                .entering(motion, Enter::Fade)
                .leaving(motion, Exit::Linger),
        );
    }
    let mut top = Row::new()
        .width(FILL)
        .align_items(Alignment::Start)
        .hit_test(HitTestBehavior::ContentOnly)
        .child(chip_place)
        .child(Spacer::new().flex(1.0).pointer_events_none())
        // A cell too low for the two of them has the bar alone.
        .flex_shrink(1.0)
        .shrink_limit(ShrinkLimit::Drop);
    // Between the edges of the picture, above the bar.
    let card_room = (size.0 - 2.0 * INSET, size.1 - 3.0 * INSET - BAR);
    // Where a cell is too small for the card there is none; it stays open,
    // and is there again when the cell has the room.
    let holds_card = card_room.0 >= CARD_LEAST.0 && card_room.1 >= CARD_LEAST.1;
    if view.diagnostics_open
        && holds_card
        && let Some(card) = super::diagnostics::stream_card(
            tokens,
            model,
            (&place.id("stream-diagnostics"), view.name()),
            &stream.note,
            // Beside the chip of who shares.
            (card_room.0 - CHIP_ROOM, card_room.1),
            if hidden {
                CursorIcon::None
            } else {
                CursorIcon::Pointer
            },
        )
    {
        top = top.child(card);
    }
    let layer = Column::new()
        .width(FILL)
        .height(FILL)
        .padding(INSET)
        .hit_test(HitTestBehavior::ContentOnly)
        .child(top)
        .child(Spacer::new().flex(1.0).pointer_events_none());
    let holds_bar = size.0 >= BAR_LEAST.0 && size.1 >= BAR_LEAST.1;
    let mut bar_place = Stack::new()
        .hit_test(HitTestBehavior::ContentOnly)
        .flex(1.0)
        .height(BAR)
        .keeps_leaving();
    if !holds_bar {
        // A double click still leads onto the whole screen, which has it.
    } else if overlays {
        let bar = control_bar(tokens, model, stream, view, (place, size.0 - 2.0 * INSET));
        let bar = place.holding().follow(bar);
        bar_place = bar_place.child(
            bar.entering(motion, Enter::Fade)
                .leaving(motion, Exit::Linger),
        );
    } else if let Place::Window(window, _) = place {
        bar_place = bar_place.child(stand_ins(model, window, place));
    }
    let bottom = Row::new()
        .width(FILL)
        .height(BAR)
        .hit_test(HitTestBehavior::ContentOnly)
        .child(bar_place);
    let stack = stack.child(layer.child(bottom));
    let stack = match place {
        Place::Screen(parking) => stack.child(
            Column::new()
                .absolute(0.0, 0.0, FILL, FILL)
                .align_items(Alignment::Center)
                .justify(Justify::End)
                .hit_test(HitTestBehavior::ContentOnly)
                .child(parking_slot(tokens, parking, overlays)),
        ),
        Place::Window(..) => stack,
    };
    // The camera of the one who shares lies over all of it, so that it can
    // be taken hold of wherever it is.
    match view.camera {
        Some(inset) if !inset.hidden => {
            let pointer = if hidden {
                CursorIcon::None
            } else {
                CursorIcon::Move
            };
            stack.child(camera_layer(
                tokens,
                model,
                view.name(),
                (inset, place),
                (size, pointer),
            ))
        }
        _ => stack,
    }
}

/// What takes a double click on the picture, which leads onto the whole
/// screen and back: over the picture, and under all that lies on it.
///
/// It holds nothing. The toolkit keeps the click on whatever is in an
/// element with a double click back for as long as it may become one: a
/// button in it would answer half a second late.
fn double_click_area(model: &ShellModel, stream: StreamName, place: Place<'_>) -> Stack {
    Stack::new()
        .id(place.id("stream-double-click"))
        .absolute(0.0, 0.0, FILL, FILL)
        .on_dblclick(model.command(toggle_full_screen(stream, place)))
}

/// Onto the whole screen from the window, and back.
fn toggle_full_screen(stream: StreamName, place: Place<'_>) -> Command {
    Command::SetStreamFullscreen((!place.is_screen()).then_some(stream))
}

/// Why the stream has no picture right now, in the middle of where the
/// picture would be: one quiet line, wrapped where the picture is narrow.
pub(crate) fn problem(tokens: &Tokens, id: &str, said: &str) -> Column {
    Column::new()
        .width(FILL)
        .height(FILL)
        .padding(PROBLEM_INSET)
        .align_items(Alignment::Center)
        .justify(Justify::Center)
        .pointer_events_none()
        .child(
            paragraph(TextRole::Detail, tokens.text_muted, said)
                .id(id)
                .max_width(PROBLEM_WIDTH),
        )
}

/// Who shares the stream, that it is live, and its format. `id` is that of
/// the name.
fn owner_chip(tokens: &Tokens, stream: &RoomStream, owner: Option<&RoomMember>, id: &str) -> Row {
    let mut chip = surfaced!(
        Row::new()
            .height(CHIP)
            .padding_left(6.0)
            .padding_right(10.0)
            .spacing(8.0)
            .align_items(Alignment::Center),
        Surface {
            radius: RADIUS_CONTROL,
            ..tokens.overlay_chip
        }
    );
    // Beside a diagnostics card on a narrow picture the chip gives way:
    // the format of the stream goes, then the name ends in an ellipsis. In
    // the smallest cells "Live" goes after them.
    if let Some(owner) = owner {
        chip = chip
            .child(avatar(tokens, &owner.avatar, AvatarLook::plain(22.0)))
            .child(text(TextRole::Label, tokens.text, &owner.name).id(id));
    }
    chip.child(
        Row::new()
            .height(20.0)
            .padding_horizontal(7.0)
            .spacing(5.0)
            .align_items(Alignment::Center)
            .rounded(RADIUS_CHIP)
            .background(tokens.accent)
            .flex_shrink(1.0)
            .shrink_order(1)
            .shrink_limit(ShrinkLimit::Drop)
            .child(
                Rect::new(6.0, 6.0)
                    .rounded(3.0)
                    .background(tokens.on_accent),
            )
            .child(fixed(
                TextRole::CaptionStrong,
                tokens.on_accent,
                msg::common_live(),
            )),
    )
    .child(
        fixed(TextRole::Code, tokens.text_secondary, &stream.quality)
            .flex_shrink(1.0)
            .shrink_order(-1)
            .shrink_limit(ShrinkLimit::Drop),
    )
    .flex_shrink(1.0)
    .shrink_limit(ShrinkLimit::Content)
}
