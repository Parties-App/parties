//! The bar of controls along the bottom of a stream ([`control_bar`]): the
//! way back, the sound, who watches, and the buttons.

use std::sync::Arc;

use lurq::{
    app::ctx::Placement,
    components::{Button, Row, Spacer},
    layout::{
        Alignment,
        layout_kind::{Justify, ShrinkLimit},
    },
    node::Element,
};

use super::{
    Drawn, SLOT_WIDTH,
    controls::{
        BAR_BUTTON, BAR_ENDS, BAR_SPACING, BarControl, VOLUME_LEAST, controls, placed, slot,
    },
    on_picture::OnPicture,
    toggle_full_screen,
};
use crate::{
    commands::Command,
    components::{
        control::{Named, Off, Said, control},
        icon::{Icon, icon},
        icon_button, room_stage,
        slider::{percent_behind, slider_held},
        surface::{FILL, surfaced},
        unavailable::Unavailable,
    },
    model::{RoomStream, StreamView},
    msg,
    theme::{
        Surface, TextRole, Tokens,
        tokens::{RADIUS_BLOCK, RADIUS_CHIP, RADIUS_CONTROL},
        typography::{figures, fixed},
    },
    view_model::ShellModel,
};

/// Width of the volume slider.
const VOLUME_WIDTH: f32 = 112.0;
/// Side of a button on a small picture.
const SMALL_BUTTON: f32 = 28.0;
/// The room between two controls of the small bar, and to its edges.
const SMALL_SPACING: f32 = 4.0;

/// A button of the bar; lit while what it shows is on.
pub(crate) fn bar_button(tokens: &Tokens, glyph: Icon, lit: bool) -> Button {
    square(tokens, glyph, lit, (BAR_BUTTON, RADIUS_CONTROL))
}

/// The same on a picture of the size of `on`, and a stop of Tab or none.
fn button_on(
    tokens: &Tokens,
    (glyph, lit): (Icon, bool),
    (on, stops): (OnPicture, bool),
) -> Button {
    let size = if on.is_large() {
        (BAR_BUTTON, RADIUS_CONTROL)
    } else {
        (SMALL_BUTTON, RADIUS_CHIP)
    };
    square(tokens, glyph, lit, size).tab_stop(stops)
}

/// The end of the chain of `button`, which is `control` in a bar on a picture of
/// the size of `on`: what it is called. Over a small bar the tooltip would cover
/// the short card of diagnostics, so there it stands below.
fn called(button: Button, name: &str, (control, on): (BarControl, OnPicture)) -> Element {
    let placement = if on.is_large() {
        Placement::Top
    } else {
        Placement::Bottom
    };
    button.named_among(name, control.key(), placement)
}

fn square(tokens: &Tokens, glyph: Icon, lit: bool, (side, radius): (f32, f32)) -> Button {
    let (surface, color, hover) = if lit {
        (tokens.control_lit, tokens.accent, tokens.control_lit.fill)
    } else {
        (tokens.control, tokens.text, tokens.control_hover.fill)
    };
    surfaced!(
        icon_button(tokens, glyph, 16.0, color, (side, side), radius, hover),
        Surface { radius, ..surface }
    )
}

/// The sound of the stream: the speaker that mutes it for the
/// user, the slider of its volume and the number the slider stands at.
///
/// A stream without sound the user can hear (a camera, a share without
/// sound, the user's own share) has the three dimmed and inert: there is
/// nothing for them to act on. A muted stream keeps its slider, which
/// then says how loud the stream is once it is heard again.
///
/// A small picture has no number, and a narrow one no slider either.
fn sound_controls(
    tokens: &Tokens,
    model: &ShellModel,
    (view, has_slider): (&StreamView, bool),
    Drawn {
        place, on, stops, ..
    }: Drawn<'_>,
) -> Row {
    let stops = stops.at_the_bar();
    let silent = view.muted || !view.has_sound;
    let glyph = if silent {
        Icon::SpeakerOff
    } else {
        Icon::Speaker
    };
    let mute = control(tokens)
        .id(place.id("stream-mute"))
        .tab_stop(stops)
        .align_items(Alignment::Center)
        .child(icon(glyph, 16.0, tokens.text_secondary));
    let mute = if on.is_large() {
        mute.height(BAR_BUTTON)
    } else {
        mute.size(SMALL_BUTTON, SMALL_BUTTON)
            .justify(Justify::Center)
    };
    let mute = if view.has_sound {
        let mute = mute
            .switched(view.muted)
            .on_click(model.command_if_meant(Command::SetStreamMuted(view.name(), !view.muted)));
        if view.muted { mute.class("on") } else { mute }
    } else {
        mute.off()
    };
    let mute = called(mute, msg::control_mute_stream(), (BarControl::Mute, on));
    let sound = Row::new()
        .key("sound")
        .id(place.id("stream-sound"))
        .spacing(spacing(on))
        .align_items(Alignment::Center)
        .flex_shrink(1.0)
        .shrink_order(-1)
        .child(slot(place, BarControl::Mute, mute))
        .unavailable_if(!view.has_sound);
    if !has_slider {
        return sound;
    }
    let name = view.name();
    let id = place.id("stream-volume");
    let called = (id.as_str(), msg::control_stream_volume());
    let (volume, range) = (
        model.stream_volume_signal(name),
        (0, StreamView::VOLUME_MAX),
    );
    let (held, sent) = (Arc::clone(&place.holding().slider), model.clone());
    let changed = move |volume| sent.dispatch(Command::SetStreamVolume(name, volume));
    let volume = slider_held(tokens, called, (volume, range), changed, (held, stops));
    // Where the bar is short the number goes, then the slider narrows.
    let volume = volume
        .width(VOLUME_WIDTH)
        .min_width(VOLUME_LEAST)
        .flex_shrink(1.0);
    let sound = sound.child(placed(place, BarControl::Volume, volume));
    if !on.is_large() {
        return sound;
    }
    let percent = msg::common_percent(view.volume);
    sound.child(
        percent_behind(
            figures(fixed(TextRole::Caption, tokens.text_secondary, &percent))
                .id(place.id("stream-volume-value")),
        )
        .flex_shrink(1.0)
        .shrink_order(-1)
        .shrink_limit(ShrinkLimit::Drop),
    )
}

/// The room between two controls.
const fn spacing(on: OnPicture) -> f32 {
    if on.is_large() {
        BAR_SPACING
    } else {
        SMALL_SPACING
    }
}

/// What the way back is called: the tiles of the room are there again only after the
/// last of the streams, and not beside the page of an activity.
pub(super) fn back_name(model: &ShellModel) -> &'static str {
    let has_page = model.activity_page().is_some_and(|page| page.on_canvas);
    if model.watches_several() || has_page {
        msg::strip_stop()
    } else {
        msg::control_back_to_room()
    }
}

/// The bar along the bottom: volume, who watches, and the buttons. A
/// stream is watched as it is sent, so nothing here chooses a quality.
///
/// On the whole screen its two halves are equally wide and leave the middle
/// to the cursor parking slot, which is drawn over it. Which controls there are
/// says [`controls`].
pub(super) fn control_bar(
    tokens: &Tokens,
    model: &ShellModel,
    stream: &RoomStream,
    view: &StreamView,
    drawn: Drawn<'_>,
) -> Row {
    let Drawn { place, on, .. } = drawn;
    let has = controls(view, on, place.is_screen());
    let button = |control| {
        let element = bar_control(tokens, model, view, (control, drawn));
        element.map(|element| slot(place, control, element))
    };
    let back = has.first().copied().and_then(button);
    let buttons = has[1..].iter().copied().filter_map(button);
    let sound = has.contains(&BarControl::Mute).then(|| {
        let has_slider = has.contains(&BarControl::Volume);
        sound_controls(tokens, model, (view, has_slider), drawn)
    });
    // Who watches gives way before the volume does: it is the one thing here
    // that stands at the right, and a row that had to give way does not grow a
    // space again.
    let watching = room_stage::watching_label(stream).filter(|_| on.is_large() && sound.is_some());
    let row = || {
        Row::new()
            .spacing(spacing(on))
            .align_items(Alignment::Center)
    };
    let bar = surfaced!(
        row()
            .id(place.id("stream-bar"))
            .width(FILL)
            .height(on.sizes().bar),
        Surface {
            radius: if on.is_large() {
                RADIUS_BLOCK
            } else {
                RADIUS_CONTROL
            },
            ..tokens.overlay_panel
        }
    );
    let ends = if on.is_large() {
        BAR_ENDS
    } else {
        (SMALL_SPACING, SMALL_SPACING)
    };
    // How many watch, where the party told: it tells the one who shares.
    let watching = watching.map(|watching| {
        Row::new()
            .spacing(BAR_SPACING)
            .align_items(Alignment::Center)
            .flex_shrink(1.0)
            .shrink_order(-2)
            .shrink_limit(ShrinkLimit::Drop)
            .child(icon(Icon::Watching, 14.0, tokens.text_muted))
            .child(
                fixed(TextRole::Caption, tokens.text_secondary, &watching)
                    .id(place.id("stream-watching")),
            )
    });
    let space = || Spacer::new().flex(1.0);
    if place.is_screen() {
        let left = row().flex(1.0).padding_left(ends.0);
        let left = with(left, back.into_iter().chain(sound)).child(space());
        let right = row().flex(1.0).padding_right(ends.1).child(space());
        let right = with(right, watching.into_iter().chain(buttons));
        return bar
            .child(left)
            .child(Spacer::new().width(SLOT_WIDTH))
            .child(right);
    }
    // The volume and who watches take what the buttons leave and give way
    // inside their own row, so the buttons stand at the right edge whatever
    // went.
    let mut beside_buttons = with(row().key("beside-buttons").flex(1.0), sound);
    if on.is_large() {
        beside_buttons = beside_buttons.child(space());
    }
    let bar = bar.padding_left(ends.0).padding_right(ends.1);
    let bar = with(bar, back).child(with(beside_buttons, watching));
    with(bar, buttons)
}

/// `row` with `parts` after what is in it.
fn with(row: Row, parts: impl IntoIterator<Item = Row>) -> Row {
    parts.into_iter().fold(row, Row::child)
}

/// The button of the bar that is `control`; `None` for the two of the sound,
/// which stand together ([`sound_controls`]).
fn bar_control(
    tokens: &Tokens,
    model: &ShellModel,
    view: &StreamView,
    (control, drawn): (BarControl, Drawn<'_>),
) -> Option<Element> {
    let Drawn { place, on, .. } = drawn;
    let name = view.name();
    let look = (on, drawn.stops.at_the_bar());
    let button = |glyph, lit| button_on(tokens, (glyph, lit), look);
    let (button, words) = match control {
        BarControl::Mute | BarControl::Volume => return None,
        // The stream is not watched any more: with the last one the tiles of
        // the room come back.
        BarControl::Back => (
            button(Icon::Back, false)
                .id(place.id("stream-back"))
                .on_click(model.changes_watching(Command::LeaveStream(name))),
            back_name(model),
        ),
        // The camera of the one who shares: lit while its small picture is on
        // the stream; a press puts it away, or brings it back.
        BarControl::Camera => {
            let shown = view.camera.is_some_and(|inset| !inset.hidden);
            let glyph = if shown { Icon::Camera } else { Icon::CameraOff };
            let toggle = button(glyph, shown)
                .id(place.id("stream-camera-toggle"))
                .on_click(model.command_if_meant(Command::SetStreamCameraShown(name, !shown)));
            let toggle = if shown { toggle.class("on") } else { toggle };
            (toggle.switched(shown), msg::control_show_camera())
        }
        BarControl::Diagnostics => {
            let open = view.diagnostics_open;
            let toggle = button(Icon::Speaking, open)
                .id(place.id("stream-diagnostics-toggle"))
                .on_click(model.command_if_meant(Command::SetStreamDiagnostics(name, !open)));
            let toggle = if open { toggle.class("on") } else { toggle };
            (toggle.expanded(open), msg::control_diagnostics())
        }
        BarControl::OwnWindow => (
            button(Icon::PopOut, false)
                .id(place.id("stream-pop-out"))
                .on_click(model.changes_watching(Command::PopOutStream(name))),
            msg::control_pop_out(),
        ),
        // The same button leaves the whole screen again.
        BarControl::FullScreen => {
            let (glyph, words) = if place.is_screen() {
                (Icon::FullscreenExit, msg::control_leave_fullscreen())
            } else {
                (Icon::Fullscreen, msg::control_fullscreen())
            };
            let toggle = button(glyph, false)
                .id(place.id("stream-fullscreen"))
                .on_click(model.command_if_meant(toggle_full_screen(name, place)));
            (toggle, words)
        }
    };
    Some(called(button, words, (control, on)))
}
