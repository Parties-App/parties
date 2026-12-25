//! Watching a stream: the stream fills the middle panel, with who shares it
//! and its format at the top left, the diagnostics card at the top right
//! ([`super::diagnostics`]), a bar of controls along the bottom, and a strip
//! of the other streams and the people of the room under it
//! ([`super::stream_strip`]).
//!
//! The picture is the live picture of the stream while it has one
//! ([`stream_picture`]), else the preview picture the room has of it. A stream
//! that cannot be shown right now says why in one quiet line where its
//! picture would be ([`StreamView::problem`]).
//!
//! A stream is watched as it is sent: the bar has no choice of quality.
//!
//! When the one who shares the screen on show has a camera on as well, the
//! camera is a small picture in a corner of the stream (`camera_layer`):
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
//!
//! A stream that was moved to a window of its own
//! ([`PopOut`](super::pop_out::PopOut)) is not drawn here: its place says
//! where it is, and brings it back.

use std::sync::Arc;

use lurq::{
    app::events::DragEvent,
    components::{Button, Column, Rect, Row, Spacer, Stack, Video},
    layout::{
        Alignment,
        layout_kind::{Justify, ShrinkLimit},
    },
    node::{CursorIcon, Element, HitTestBehavior},
};

pub(crate) use self::fullscreen::StreamFullscreen;
pub use self::fullscreen::{FULLSCREEN_BAR_LINGER, PARKING_REST};
use self::{
    fullscreen::{Parking, SLOT_WIDTH, parking_slot},
    windowed::{InWindow, StreamInWindow, StreamInWindowProps, stand_ins},
};
use super::{
    avatar::{AvatarLook, avatar},
    control::{Named, Off, Said, control, dragged},
    icon::{Icon, icon},
    icon_button,
    party_settings::primary_button,
    slider::{percent_behind, slider, slider_held},
    stream_still::stream_still,
    stream_strip::{GAP, STRIP, StreamStrip, StreamStripProps},
    surface::{FILL, surfaced, throwing},
};
use crate::{
    commands::Command,
    model::{
        CameraInset, InsetFrame, InsetMargins, RoomMember, RoomStream, StreamSource, StreamView,
        UserId, VoiceRoom,
    },
    msg,
    theme::{
        Animated, Enter, Exit, Surface, TextRole, Tokens,
        tokens::{RADIUS_BLOCK, RADIUS_CHIP, RADIUS_CONTROL, RADIUS_MENU},
        typography::{figures, fixed, paragraph, text},
    },
    view_model::ShellModel,
};

mod fullscreen;
mod windowed;

/// Distance of the overlays from the edge of the picture.
const INSET: f32 = 12.0;
/// Height of the chip at the top left and of the bar along the bottom.
const CHIP: f32 = 34.0;
/// The width the chip of who shares keeps beside a diagnostics card of
/// two columns: where the picture has less, the card has one column.
const CHIP_ROOM: f32 = 240.0;
const BAR: f32 = 46.0;
/// Width of the volume slider.
const VOLUME_WIDTH: f32 = 112.0;
/// The least the slider of the volume is, on a bar that is short.
const VOLUME_LEAST: f32 = 56.0;
/// Side of a button of the bar.
const BAR_BUTTON: f32 = 34.0;
/// The widest the line gets that says why a stream has no picture, and
/// the room it keeps to the edges of the picture.
const PROBLEM_WIDTH: f32 = 440.0;
const PROBLEM_INSET: f32 = 24.0;
/// The room the small picture of a camera keeps to what lies along the top
/// and the bottom of the stream while it rests in a corner.
const CAMERA_CLEARANCE: f32 = 8.0;
/// Where that picture rests: beside the edges of the stream, under who
/// shares it and over the bar of controls.
const CAMERA_MARGINS: InsetMargins = InsetMargins {
    left: INSET,
    top: INSET + CHIP + CAMERA_CLEARANCE,
    right: INSET,
    bottom: INSET + BAR + CAMERA_CLEARANCE,
};

/// The picture of a stream in its box: the live picture while the stream
/// has one ([`ShellModel::stream_surface`]), which shows whatever frame
/// its owner drew into it last, else the still the room has of the stream
/// ([`RoomStream::preview`]): the preview picture its owner sends for
/// those who do not watch.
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
pub(crate) fn stream_picture(model: &ShellModel, stream: &RoomStream) -> Option<Element> {
    let slug = stream.source.slug();
    if let Some(live) = model.stream_surface(stream.owner, stream.source) {
        return Some(
            Video::new(live)
                .contain()
                .id(format!("stream-live-{}-{slug}", stream.owner.0))
                .width(FILL)
                .height(FILL)
                .into(),
        );
    }
    stream_still("stream", stream)
}

/// Where a stream is drawn: what follows the pointer and the keyboard there.
#[derive(Clone, Copy)]
enum Place<'a> {
    Window(&'a InWindow),
    Screen(&'a Parking),
}

/// The middle panel while a stream is watched: the stream and the strip,
/// in a stage of `size`.
pub(crate) fn stream_view(
    model: &ShellModel,
    room: &VoiceRoom,
    stream: &RoomStream,
    view: &StreamView,
    (me, size): (UserId, (f32, f32)),
) -> Column {
    let picture = StreamInWindowProps {
        model: model.clone(),
        stream: stream.clone(),
        owner: room
            .members
            .iter()
            .find(|member| member.user == stream.owner)
            .cloned(),
        view: view.clone(),
        size: (size.0, size.1 - STRIP - GAP),
    };
    let strip = StreamStripProps {
        model: model.clone(),
        me,
        room: room.clone(),
        on_show: (stream.owner, stream.source),
        popped_out: view.popped_out,
        width: size.0,
    };
    // Named, both: a component without a key is another one whenever
    // something before it has a component more or less.
    let picture = Element::component_keyed::<StreamInWindow>("stream-in-window", picture);
    let strip = Element::component_keyed::<StreamStrip>("stream-strip", strip);
    Column::new()
        .width(FILL)
        .flex(1.0)
        .spacing(GAP)
        .child(picture)
        .child(strip)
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
    let on_screen = matches!(place, Place::Screen(_));
    let mut stack = surfaced!(
        Stack::new()
            .id("stream-view")
            .clip()
            .ref_element(model.stream_area()),
        Surface {
            // On the whole screen the picture reaches the corners.
            radius: if view.fullscreen { 0.0 } else { RADIUS_MENU },
            ..tokens.well
        }
    );
    // On the whole screen the pointer is hidden with the bar. What stays on
    // the picture and has a pointer of its own hides it too.
    let hidden = on_screen && !overlays;
    if hidden {
        stack = stack.cursor(CursorIcon::None);
    }
    if view.popped_out {
        // The stream is drawn in its own window, once: here is where it
        // went, and the way back.
        return stack.child(in_own_window(tokens, model));
    }
    if view.problem.is_empty() {
        // The whole picture, as on a tile: a shared screen is not cropped.
        if let Some(picture) = stream_picture(model, stream) {
            stack = stack.child(picture);
        }
    } else {
        // No picture can be made right now: what the surface holds is the
        // last one from before, and is not shown as if it were live.
        stack = stack.child(problem(tokens, &view.problem));
    }
    stack = stack.child(double_click_area(model, view));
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
            owner_chip(tokens, stream, owner)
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
        .child(Spacer::new().flex(1.0).pointer_events_none());
    if view.diagnostics_open
        && let Some(card) = super::diagnostics::stream_card(
            tokens,
            model,
            &stream.note,
            // Between the edges of the picture, above the bar, beside
            // the chip of who shares.
            (size.0 - 2.0 * INSET - CHIP_ROOM, size.1 - 3.0 * INSET - BAR),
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
    let mut bar_place = Stack::new()
        .hit_test(HitTestBehavior::ContentOnly)
        .flex(1.0)
        .height(BAR)
        .keeps_leaving();
    if overlays {
        let bar = control_bar(tokens, model, stream, view, place);
        let bar = match place {
            Place::Window(window) => window.follow(bar),
            Place::Screen(parking) => parking.follow(bar),
        };
        bar_place = bar_place.child(
            bar.entering(motion, Enter::Fade)
                .leaving(motion, Exit::Linger),
        );
    } else if let Place::Window(window) = place {
        bar_place = bar_place.child(stand_ins(window));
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
        Place::Window(_) => stack,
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
            match camera_layer(tokens, model, stream, inset, pointer) {
                Some(layer) => stack.child(layer),
                None => stack,
            }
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
fn double_click_area(model: &ShellModel, view: &StreamView) -> Stack {
    Stack::new()
        .id("stream-double-click")
        .absolute(0.0, 0.0, FILL, FILL)
        .on_dblclick(model.command(Command::SetStreamFullscreen(!view.fullscreen)))
}

/// What stands where the stream would be while it is in a window of its
/// own: that it is, and the way back.
fn in_own_window(tokens: &Tokens, model: &ShellModel) -> Column {
    Column::new()
        .id("stream-popped-out")
        .width(FILL)
        .height(FILL)
        .padding(PROBLEM_INSET)
        .spacing(6.0)
        .align_items(Alignment::Center)
        .justify(Justify::Center)
        .child(icon(Icon::PopOut, 28.0, tokens.text_muted))
        .child(Spacer::new().height(6.0))
        .child(
            text(TextRole::Title, tokens.text, msg::stream_own_window())
                .id("stream-popped-out-line"),
        )
        .child(text(
            TextRole::Detail,
            tokens.text_muted,
            msg::stream_own_window_hint(),
        ))
        .child(Spacer::new().height(10.0))
        .child(
            primary_button(
                tokens,
                "stream-return",
                Some(Icon::PopIn),
                msg::stream_bring_back(),
            )
            .on_click(model.command(Command::ReturnStream)),
        )
}

/// The camera of the member whose screen is on show: a small picture in a
/// corner of the stream, with rounded corners and the edge of a panel.
///
/// It lies in a layer of its own over the stream, which takes no press
/// itself. A drag moves the picture with the pointer and never out of the
/// stream's area; let go, it goes to the nearest corner
/// ([`Command::MoveStreamCamera`]); the arrows move it from corner to
/// corner. The arithmetic is the model's
/// ([`InsetFrame`]); where the picture is during a drag is the toolkit's
/// ([`ShellModel::camera_drag_signal`]).
///
/// The pointer over it is `pointer`.
///
/// `None` until the area of the stream was laid out once: the picture is
/// placed by the size of the area.
fn camera_layer(
    tokens: &Tokens,
    model: &ShellModel,
    stream: &RoomStream,
    inset: CameraInset,
    pointer: CursorIcon,
) -> Option<Stack> {
    let area = model.stream_area_size();
    if area.0 <= 0.0 || area.1 <= 0.0 {
        return None;
    }
    let live = model.stream_surface(stream.owner, StreamSource::Camera);
    let size = InsetFrame::size_in(
        area,
        live.as_ref().map(|image| (image.width(), image.height())),
    );
    let frame = InsetFrame {
        area,
        size,
        margins: CAMERA_MARGINS,
    };
    let drag = model.camera_drag_signal();
    let rest = frame.rest(inset.corner);
    let held = drag.get();
    let (x, y) = held.unwrap_or(rest);

    let picture: Element = match live {
        Some(live) => Video::new(live)
            .cover()
            .id(format!("stream-camera-live-{}", stream.owner.0))
            .width(FILL)
            .height(FILL)
            .into(),
        // Asked for, and no picture yet.
        None => Row::new()
            .width(FILL)
            .height(FILL)
            .align_items(Alignment::Center)
            .justify(Justify::Center)
            .child(icon(Icon::Camera, 20.0, tokens.text_muted))
            .into(),
    };
    let (let_go, by_key) = (model.clone(), model.clone());
    let (moving, ending) = (drag.clone(), drag);
    let small = dragged(tokens, Stack::new(), move |right, down| {
        let to = inset.corner.beside((right, down));
        if to != inset.corner {
            by_key.dispatch(Command::MoveStreamCamera(to));
        }
    })
    .id("stream-camera")
    .class(inset.corner.slug())
    .size(size.0, size.1)
    .rounded(RADIUS_BLOCK)
    .clip()
    .background(tokens.well.fill)
    .cursor(pointer)
    .on_drag_move(move |event: DragEvent| {
        // The render that made this handler may be a move behind: the
        // signal says where the picture is now.
        let from = moving.get_untracked().unwrap_or(rest);
        moving.set(Some(frame.moved(from, (event.delta_x, event.delta_y))));
    })
    .on_drag_end(move |_: DragEvent| {
        if let Some(at) = ending.get_untracked() {
            ending.set(None);
            let_go.dispatch(Command::MoveStreamCamera(frame.nearest(at)));
        }
    })
    .child(picture)
    // The edge of a panel, over the picture.
    .child(
        Rect::new(FILL, FILL)
            .absolute(0.0, 0.0, FILL, FILL)
            .rounded(RADIUS_BLOCK)
            .border_inside(1.0, tokens.overlay_panel.border)
            .pointer_events_none(),
    );
    let small = if held.is_some() {
        small.class("dragged")
    } else {
        small
    };
    Some(
        Stack::new()
            .id("stream-camera-layer")
            .absolute(0.0, 0.0, FILL, FILL)
            // Only the small picture takes the pointer: everything else of
            // the stream stays within reach under the layer.
            .hit_test(HitTestBehavior::ContentOnly)
            .child(
                // What places the picture and what throws its shadow is
                // around it: the tooltip hangs from the picture itself.
                throwing(
                    Stack::new()
                        .absolute(x, y, size.0, size.1)
                        .rounded(RADIUS_BLOCK),
                    tokens.menu.shadow,
                )
                .child(
                    // By its key it is the same one when the bar, which has
                    // such controls too, comes and goes.
                    small
                        .named_if(msg::control_stream_camera(), pointer != CursorIcon::None)
                        .key("stream-camera"),
                ),
            ),
    )
}

/// Why the stream has no picture right now, in the middle of where the
/// picture would be: one quiet line, wrapped where the picture is narrow.
pub(crate) fn problem(tokens: &Tokens, said: &str) -> Column {
    Column::new()
        .width(FILL)
        .height(FILL)
        .padding(PROBLEM_INSET)
        .align_items(Alignment::Center)
        .justify(Justify::Center)
        .pointer_events_none()
        .child(
            paragraph(TextRole::Detail, tokens.text_muted, said)
                .id("stream-problem")
                .max_width(PROBLEM_WIDTH),
        )
}

/// Who shares the stream, that it is live, and its format.
fn owner_chip(tokens: &Tokens, stream: &RoomStream, owner: Option<&RoomMember>) -> Row {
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
    // the format of the stream goes, then the name ends in an ellipsis.
    if let Some(owner) = owner {
        chip = chip
            .child(avatar(tokens, &owner.avatar, AvatarLook::plain(22.0)))
            .child(text(TextRole::Label, tokens.text, &owner.name).id("stream-view-owner"));
    }
    chip.child(
        Row::new()
            .height(20.0)
            .padding_horizontal(7.0)
            .spacing(5.0)
            .align_items(Alignment::Center)
            .rounded(RADIUS_CHIP)
            .background(tokens.accent)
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

/// A button of the bar; lit while what it shows is on.
pub(crate) fn bar_button(tokens: &Tokens, glyph: Icon, lit: bool) -> Button {
    let (surface, color, hover) = if lit {
        (tokens.control_lit, tokens.accent, tokens.control_lit.fill)
    } else {
        (tokens.control, tokens.text, tokens.control_hover.fill)
    };
    surfaced!(
        icon_button(
            tokens,
            glyph,
            16.0,
            color,
            (BAR_BUTTON, BAR_BUTTON),
            RADIUS_CONTROL,
            hover,
        ),
        Surface {
            radius: RADIUS_CONTROL,
            ..surface
        }
    )
}

/// The sound of the stream on show: the speaker that mutes it for the
/// user, the slider of its volume and the number the slider stands at.
///
/// A stream without sound the user can hear (a camera, a share without
/// sound, the user's own share) has the three dimmed and inert: there is
/// nothing for them to act on. A muted stream keeps its slider, which
/// then says how loud the stream is once it is heard again.
fn sound_controls(tokens: &Tokens, model: &ShellModel, view: &StreamView, place: Place<'_>) -> Row {
    let silent = view.muted || !view.has_sound;
    let glyph = if silent {
        Icon::SpeakerOff
    } else {
        Icon::Speaker
    };
    let mute = control(tokens)
        .id("stream-mute")
        .height(BAR_BUTTON)
        .align_items(Alignment::Center)
        .child(icon(glyph, 16.0, tokens.text_secondary));
    let mute = if view.has_sound {
        let mute = mute
            .switched(view.muted)
            .on_click(model.command(Command::SetStreamMuted(!view.muted)));
        if view.muted { mute.class("on") } else { mute }
    } else {
        mute.off()
    };
    let percent = msg::common_percent(view.volume);
    let called = ("stream-volume", msg::control_stream_volume());
    let (volume, range) = (model.stream_volume_signal(), (0, StreamView::VOLUME_MAX));
    let volume = match place {
        Place::Window(window) => slider_held(
            tokens,
            called,
            volume,
            range,
            Arc::clone(&window.slider_held),
        ),
        Place::Screen(_) => slider(tokens, called, volume, range),
    };
    // Where the bar is short the number goes, then the slider narrows.
    let controls = Row::new()
        .id("stream-sound")
        .spacing(10.0)
        .align_items(Alignment::Center)
        .flex_shrink(1.0)
        .shrink_order(-1)
        .child(mute.named(msg::control_mute_stream()))
        .child(
            volume
                .width(VOLUME_WIDTH)
                .min_width(VOLUME_LEAST)
                .flex_shrink(1.0),
        )
        .child(
            percent_behind(
                figures(fixed(TextRole::Caption, tokens.text_secondary, &percent))
                    .id("stream-volume-value"),
            )
            .flex_shrink(1.0)
            .shrink_order(-1)
            .shrink_limit(ShrinkLimit::Drop),
        );
    if view.has_sound {
        controls
    } else {
        controls
            .opacity(0.45)
            .class("inert")
            .inert(true)
            .pointer_events_none()
    }
}

/// The bar along the bottom: volume, who watches, and the buttons. A
/// stream is watched as it is sent, so nothing here chooses a quality.
///
/// On the whole screen its two halves are equally wide and leave the middle
/// to the cursor parking slot, which is drawn over it.
fn control_bar(
    tokens: &Tokens,
    model: &ShellModel,
    stream: &RoomStream,
    view: &StreamView,
    place: Place<'_>,
) -> Row {
    let watching = super::room_stage::watching_label(stream);
    let diagnostics = bar_button(tokens, Icon::Speaking, view.diagnostics_open)
        .id("stream-diagnostics-toggle")
        .on_click(model.command(Command::SetStreamDiagnostics(!view.diagnostics_open)));
    let diagnostics = if view.diagnostics_open {
        diagnostics.class("on")
    } else {
        diagnostics
    }
    .expanded(view.diagnostics_open)
    .named(msg::control_diagnostics());

    // Back to the tiles of the room: the stream is not watched any more.
    let back = bar_button(tokens, Icon::Back, false)
        .id("stream-back")
        .on_click(model.command(Command::CloseStream))
        .named(msg::control_back_to_room());
    let sound = sound_controls(tokens, model, view, place);
    // How many watch, where the party told: it tells the one who shares.
    let watching = watching.map(|watching| {
        Row::new()
            .spacing(10.0)
            .align_items(Alignment::Center)
            .flex_shrink(1.0)
            .shrink_order(-2)
            .shrink_limit(ShrinkLimit::Drop)
            .child(icon(Icon::Watching, 14.0, tokens.text_muted))
            .child(fixed(TextRole::Caption, tokens.text_secondary, &watching).id("stream-watching"))
    });
    let mut buttons = Vec::with_capacity(4);
    // The camera of the one who shares: lit while its small picture is on
    // the stream; a press puts it away, or brings it back.
    if let Some(inset) = view.camera {
        let shown = !inset.hidden;
        let glyph = if shown { Icon::Camera } else { Icon::CameraOff };
        let toggle = bar_button(tokens, glyph, shown)
            .id("stream-camera-toggle")
            .on_click(model.command(Command::SetStreamCameraShown(inset.hidden)));
        buttons.push(
            if shown { toggle.class("on") } else { toggle }
                .switched(shown)
                .named(msg::control_show_camera()),
        );
    }
    buttons.push(diagnostics);
    // A window of its own is not for a stream that fills the screen.
    if !view.fullscreen {
        buttons.push(
            bar_button(tokens, Icon::PopOut, false)
                .id("stream-pop-out")
                .on_click(model.command(Command::PopOutStream))
                .named(msg::control_pop_out()),
        );
    }
    // The same button leaves the whole screen again.
    let (glyph, name) = if view.fullscreen {
        (Icon::FullscreenExit, msg::control_leave_fullscreen())
    } else {
        (Icon::Fullscreen, msg::control_fullscreen())
    };
    let mut fullscreen = bar_button(tokens, glyph, false)
        .id("stream-fullscreen")
        .on_click(model.command(Command::SetStreamFullscreen(!view.fullscreen)));
    if let Place::Window(window) = place {
        fullscreen = fullscreen.ref_element(window.last.clone());
    }
    buttons.push(fullscreen.named(name));

    let row = || Row::new().spacing(10.0).align_items(Alignment::Center);
    let bar = surfaced!(
        row().id("stream-bar").width(FILL).height(BAR),
        Surface {
            radius: RADIUS_BLOCK,
            ..tokens.overlay_panel
        }
    );
    if matches!(place, Place::Screen(_)) {
        let left = row()
            .flex(1.0)
            .padding_left(14.0)
            .child(back)
            .child(sound)
            .child(Spacer::new().flex(1.0));
        let mut right = row()
            .flex(1.0)
            .padding_right(6.0)
            .child(Spacer::new().flex(1.0));
        if let Some(watching) = watching {
            right = right.child(watching);
        }
        for button in buttons {
            right = right.child(button);
        }
        return bar
            .child(left)
            .child(Spacer::new().width(SLOT_WIDTH))
            .child(right);
    }
    // The volume and who watches take what the buttons leave and give
    // way inside their own row, so the buttons stand at the right edge
    // whatever went. On a narrow picture the count of who watches is the
    // first to go (it is the one thing here that stands at the right, and
    // a row that had to give way does not grow a space again), and the
    // volume after it.
    let mut beside_buttons = row().flex(1.0).child(sound).child(Spacer::new().flex(1.0));
    if let Some(watching) = watching {
        beside_buttons = beside_buttons.child(watching);
    }
    let mut bar = bar
        .padding_left(14.0)
        .padding_right(6.0)
        .child(back)
        .child(beside_buttons);
    for button in buttons {
        bar = bar.child(button);
    }
    bar
}
