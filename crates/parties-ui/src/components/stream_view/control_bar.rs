//! The bar of controls along the bottom of a stream ([`control_bar`]): the
//! way back, the sound, who watches, and the buttons.

use std::sync::Arc;

use lurq::{
    components::{Button, Row, Spacer},
    layout::{
        Alignment,
        layout_kind::{Justify, ShrinkLimit},
    },
};

use super::{Drawn, Place, SLOT_WIDTH, on_picture::OnPicture, toggle_full_screen};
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
/// The least the slider of the volume is, on a bar that is short.
const VOLUME_LEAST: f32 = 56.0;
/// Side of a button of the bar, and of one on a small picture.
const BAR_BUTTON: f32 = 34.0;
const SMALL_BUTTON: f32 = 28.0;
/// The room between two controls of the small bar, and to its edges.
const SMALL_SPACING: f32 = 4.0;
/// What the bar has beside the buttons at its right: its edges, the way back
/// and the speaker with the least slider.
const BESIDE_BUTTONS: f32 = 20.0 + BAR_BUTTON + 10.0 + 26.0 + VOLUME_LEAST;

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
    view: &StreamView,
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
    let controls = Row::new()
        .id(place.id("stream-sound"))
        .spacing(spacing(on))
        .align_items(Alignment::Center)
        .flex_shrink(1.0)
        .shrink_order(-1)
        .child(mute.named(msg::control_mute_stream()))
        .unavailable_if(!view.has_sound);
    if !on.controls().slider {
        return controls;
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
    let controls = controls.child(
        volume
            .width(VOLUME_WIDTH)
            .min_width(VOLUME_LEAST)
            .flex_shrink(1.0),
    );
    if !on.is_large() {
        return controls;
    }
    let percent = msg::common_percent(view.volume);
    controls.child(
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
    if on.is_large() { 10.0 } else { SMALL_SPACING }
}

/// What the way back is called: the room is there again only after the last
/// of the streams.
pub(super) fn back_name(model: &ShellModel) -> &'static str {
    if model.watches_several() {
        msg::strip_stop()
    } else {
        msg::control_back_to_room()
    }
}

/// The bar along the bottom: volume, who watches, and the buttons. A
/// stream is watched as it is sent, so nothing here chooses a quality.
///
/// On the whole screen its two halves are equally wide and leave the middle
/// to the cursor parking slot, which is drawn over it. On a small picture the
/// controls give way one after the other ([`OnPicture::controls`]).
pub(super) fn control_bar(
    tokens: &Tokens,
    model: &ShellModel,
    stream: &RoomStream,
    view: &StreamView,
    drawn: Drawn<'_>,
) -> Row {
    let Drawn { place, on, .. } = drawn;
    let (name, has) = (view.name(), on.controls());
    let look = (on, drawn.stops.at_the_bar());
    let button = |glyph, lit| button_on(tokens, (glyph, lit), look);
    let watching = room_stage::watching_label(stream).filter(|_| on.is_large());
    let diagnostics = button(Icon::Speaking, view.diagnostics_open)
        .id(place.id("stream-diagnostics-toggle"))
        .on_click(
            model.command_if_meant(Command::SetStreamDiagnostics(name, !view.diagnostics_open)),
        );
    let diagnostics = if view.diagnostics_open {
        diagnostics.class("on")
    } else {
        diagnostics
    }
    .expanded(view.diagnostics_open)
    .named(msg::control_diagnostics());

    // The stream is not watched any more: with the last one the tiles of the
    // room come back.
    let back = button(Icon::Back, false)
        .id(place.id("stream-back"))
        .on_click(model.changes_watching(Command::LeaveStream(name)))
        .named(back_name(model));
    let sound = sound_controls(tokens, model, view, drawn);
    // How many watch, where the party told: it tells the one who shares.
    let watching = watching.map(|watching| {
        Row::new()
            .spacing(10.0)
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
    let mut buttons = Vec::with_capacity(4);
    // The camera of the one who shares: lit while its small picture is on
    // the stream; a press puts it away, or brings it back.
    if let Some(inset) = view.camera {
        let shown = !inset.hidden;
        let glyph = if shown { Icon::Camera } else { Icon::CameraOff };
        let toggle = button(glyph, shown)
            .id(place.id("stream-camera-toggle"))
            .on_click(model.command_if_meant(Command::SetStreamCameraShown(name, inset.hidden)));
        buttons.push(
            if shown { toggle.class("on") } else { toggle }
                .switched(shown)
                .named(msg::control_show_camera()),
        );
    }
    if has.diagnostics {
        buttons.push(diagnostics);
    }
    // A window of its own is not for a stream that fills the screen.
    if !place.is_screen() && has.own_window {
        buttons.push(
            button(Icon::PopOut, false)
                .id(place.id("stream-pop-out"))
                .on_click(model.changes_watching(Command::PopOutStream(name)))
                .named(msg::control_pop_out()),
        );
    }
    // The same button leaves the whole screen again.
    let (glyph, called) = if place.is_screen() {
        (Icon::FullscreenExit, msg::control_leave_fullscreen())
    } else {
        (Icon::Fullscreen, msg::control_fullscreen())
    };
    let mut fullscreen = button(glyph, false)
        .id(place.id("stream-fullscreen"))
        .on_click(model.command_if_meant(toggle_full_screen(name, place)));
    if let Place::Window(window, _) = place {
        fullscreen = fullscreen.ref_element(window.last.clone());
    }
    let fullscreen = fullscreen.named(called);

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
    if place.is_screen() {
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
        let right = right.child(fullscreen);
        return bar
            .child(left)
            .child(Spacer::new().width(SLOT_WIDTH))
            .child(right);
    }
    if !on.is_large() {
        let mut bar = bar.padding_horizontal(SMALL_SPACING);
        if has.back {
            bar = bar.child(back);
        }
        bar = bar.child(row().flex(1.0).child(sound));
        for button in buttons {
            bar = bar.child(button);
        }
        return bar.child(fullscreen);
    }
    // The volume and who watches take what the buttons leave and give
    // way inside their own row, so the buttons stand at the right edge
    // whatever went. On a narrow picture the count of who watches is the
    // first to go (it is the one thing here that stands at the right, and
    // a row that had to give way does not grow a space again), and the
    // volume after it.
    // A window too small for one stream has no volume in it at all: the
    // buttons take the room.
    let all_buttons = (buttons.len() + 1) as f32 * (BAR_BUTTON + 10.0);
    let has_sound = on.width() >= BESIDE_BUTTONS + all_buttons;
    let mut beside_buttons = row().flex(1.0);
    if has_sound {
        beside_buttons = beside_buttons.child(sound);
    }
    beside_buttons = beside_buttons.child(Spacer::new().flex(1.0));
    if let Some(watching) = watching.filter(|_| has_sound) {
        beside_buttons = beside_buttons.child(watching);
    }
    let mut bar = bar
        .padding_left(14.0)
        .padding_right(6.0)
        .child(back)
        .child(beside_buttons);
    for (order, button) in (1..).zip(buttons) {
        // There they go one after the other, but for the last.
        bar = bar.child(
            Row::new()
                .flex_shrink(1.0)
                .shrink_order(order)
                .shrink_limit(ShrinkLimit::Drop)
                .child(button),
        );
    }
    bar.child(fullscreen)
}
