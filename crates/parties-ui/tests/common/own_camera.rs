//! The user's own camera on the phone: before it is sent, and while it is.

use lurq::layout::quad::Quad;
use parties_ui::{
    fixtures::{Pictures, glass_camera_menu},
    model::{CameraSide, OwnCamera, OwnPicture, RoomStream, ShellState, StreamSource},
};

use super::{
    phone::Phone,
    room::{live, room, seen, shared, surface, videos},
};

pub const SHEET: &str = "phone-camera-sheet";
pub const PREVIEW: &str = "phone-camera-preview";
pub const TURN: &str = "phone-camera-turn";
pub const START: &str = "phone-camera-start";
pub const CANCEL: &str = "phone-camera-cancel";
/// What the system calls the camera of the other side.
pub const OTHER: u32 = 1;
/// The size a phone held upright films in.
pub const UPRIGHT: (u32, u32) = (180, 320);

/// The camera of the side that is seen, with one at the other side.
pub fn seen_from(side: CameraSide) -> OwnCamera {
    OwnCamera {
        side: Some(side),
        other: Some(OTHER),
        ..OwnCamera::default()
    }
}

/// `state` with the camera on, as the party tells it.
pub fn on(mut state: ShellState, side: CameraSide) -> ShellState {
    let user = state.me.user;
    let camera = shared();
    let mut rooms = camera.voice_rooms.iter();
    let mut streams = rooms.find_map(|room| (!room.streams.is_empty()).then_some(&room.streams));
    let like = streams.take().expect("somebody shares")[0].clone();
    room(&mut state).streams.push(RoomStream {
        owner: user,
        source: StreamSource::Camera,
        ..like
    });
    state.me.streams.camera = true;
    state.me.own_camera = seen_from(side);
    state
}

/// The user's camera turns up in the window.
pub fn films(phone: &mut Phone) {
    let own = surface(
        phone.window.model.me().voice_user,
        StreamSource::Camera,
        UPRIGHT,
    );
    live(phone, vec![own]);
}

/// The sheet of `state` comes, as far as `picture`, and the camera sees
/// something once that runs.
pub fn opens(phone: &mut Phone, picture: OwnPicture, side: CameraSide) {
    phone.change(|state| {
        state.camera_menu = glass_camera_menu(&Pictures::none()).camera_menu;
        state.me.own_camera = OwnCamera {
            picture,
            ..seen_from(side)
        };
    });
    let runs = picture == OwnPicture::Running;
    preview(phone, runs);
}

/// Whether the camera of the sheet sees something.
pub fn preview(phone: &mut Phone, runs: bool) {
    if runs {
        appears(phone);
    } else {
        phone.window.model.set_camera_preview_surface(None);
    }
    phone.settle();
}

/// The first picture of the camera of the sheet, drawn once.
pub fn appears(phone: &mut Phone) {
    let user = phone.window.model.me().user;
    let picture = surface(user, StreamSource::Camera, UPRIGHT).image;
    phone.window.model.set_camera_preview_surface(Some(picture));
    phone.window.pass();
}

/// The only live picture there is, where it is seen, and whether it is a
/// mirror.
pub fn own_picture(phone: &Phone) -> (Quad, (f32, f32, f32, f32), bool) {
    let mut there = videos(phone);
    assert_eq!(there.len(), 1, "one live picture");
    let quad = there.remove(0);
    let (x, y, width, height) = seen(&quad);
    let mirrored = width < 0.0;
    let left = if mirrored { x + width } else { x };
    (quad, (left, y, width.abs(), height), mirrored)
}
