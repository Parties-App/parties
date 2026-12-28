//! The volume of the watched stream on the phone: where it is, and a finger
//! on it.

use lurq::{app::events::TouchPhase, layout::quad::QuadContent, node::color::Color};
use parties_ui::{
    Command,
    model::{ShellState, StreamName, StreamView},
    theme::Tokens,
};

use super::{
    looks::{painted_in, safe_area},
    phone::Phone,
    room::fill,
};

pub const BUTTON: &str = "phone-stream-volume";
pub const OPEN: &str = "phone-stream-volume-open";
pub const MUTE: &str = "phone-stream-mute";
pub const SLIDER: &str = "phone-stream-volume-slider";
pub const VALUE: &str = "phone-stream-volume-value";
/// The volume the stream of the fixtures has.
pub const BEFORE: i32 = 70;
/// On the picture and beside the volume, on the stage and where it fills the
/// phone.
pub const BESIDE: (f32, f32) = (195.0, 200.0);

pub type Area = (f32, f32, f32, f32);

pub fn tokens(phone: &Phone) -> Tokens {
    Tokens::for_light(phone.window.model.light())
}

/// The page of the room at `size`, with a stream on its stage.
pub fn on_stage(state: ShellState, size: (u32, u32)) -> Phone {
    let mut phone = Phone::sized(state, size, safe_area(size));
    phone.press("phone-tab-room");
    assert!(phone.exists("phone-stage"));
    phone.sent();
    phone
}

/// The stream on the stage, and the same over the whole phone.
pub fn both(state: &ShellState, size: (u32, u32)) -> [(Phone, bool); 2] {
    [
        (on_stage(state.clone(), size), false),
        (fill(state.clone(), size), true),
    ]
}

pub fn open(phone: &mut Phone) {
    phone.window.click(BUTTON);
    phone.advance(300);
    assert!(phone.exists(OPEN) && !phone.exists(BUTTON));
}

/// It is folded up, and the stream goes on with its button.
pub fn is_folded(phone: &mut Phone) -> bool {
    !phone.exists(OPEN) && phone.exists(BUTTON)
}

/// The stream the phone shows.
pub fn view(phone: &Phone) -> StreamView {
    phone.window.model.stream_of_phone().expect("a stream")
}

/// Whether the stream has the phone for itself.
pub fn fills(phone: &Phone) -> bool {
    phone.window.model.full_screen().is_some()
}

/// What was sent since the last call, which is nothing but how loud `stream`
/// is to be.
pub fn volumes(phone: &mut Phone, stream: StreamName) -> Vec<i32> {
    let volume = |command| match command {
        Command::SetStreamVolume(name, percent) if name == stream => percent,
        other => panic!("{other:?}"),
    };
    phone.sent().into_iter().map(volume).collect()
}

pub fn finger(phone: &mut Phone, phase: TouchPhase, at: Area, share: f32) {
    let (x, y) = (at.0 + at.2 * share, at.1 + at.3 / 2.0);
    phone.window.tree.finger(1, phase, x, y, None);
    phone.window.pass();
}

pub fn slide(phone: &mut Phone, from: f32, to: f32) {
    let at = phone.bounds(SLIDER);
    finger(phone, TouchPhase::Start, at, from);
    finger(phone, TouchPhase::Move, at, (from + to) / 2.0);
    finger(phone, TouchPhase::Move, at, to);
    finger(phone, TouchPhase::End, at, to);
}

pub fn right(place: Area) -> f32 {
    place.0 + place.2
}

/// The colour of the slider left of its knob.
pub fn filled_part(phone: &mut Phone) -> Color {
    let track = tokens(phone).switch_track;
    let mut quads = painted_in(phone, SLIDER);
    quads.retain(|quad| quad.height == 4.0);
    let mut colors = quads.into_iter().filter_map(|quad| match quad.content {
        QuadContent::Rect { color, .. } if color != track => Some(color),
        _ => None,
    });
    colors.next().expect("the filled part")
}

/// Whether the element `id` is painted, and not only laid out.
pub fn is_seen(phone: &mut Phone, id: &str) -> bool {
    !painted_in(phone, id).is_empty()
}
