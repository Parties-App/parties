//! How the user's own camera looks on the phone: the sheet it is turned on from
//! at every size, the picture that is a mirror for them alone, and what is lit
//! while it is on.

mod common;

use common::{
    audit, close,
    looks::{SIZES, has_icon, ids, ink, is_surface, look, safe_area, texts},
    own_camera::{
        CANCEL, PREVIEW, SHEET, START, TURN, films, on, opens, own_picture, preview, seen_from,
    },
    phone::{Phone, SIZE},
    room::{acts, fill, is_apart, lose, quiet, videos, watched},
    voice::{at, lists, lists_at},
};
use parties_ui::{
    components::icon::Icon,
    model::{CameraSide, OwnPicture, RoomActivity},
    theme::{
        Surface, Tokens,
        tokens::{RADIUS_BLOCK, RADIUS_CONTROL},
    },
};

const STATES: [OwnPicture; 4] = [
    OwnPicture::Starting,
    OwnPicture::Running,
    OwnPicture::Refused,
    OwnPicture::Failed,
];

fn tokens(phone: &Phone) -> Tokens {
    Tokens::for_light(phone.window.model.light())
}

/// Looks at the window, and with larger texts at the element `id` alone: the
/// rest of the page does not grow with them.
fn fits(phone: &mut Phone, text: f32, id: &str, what: &str) {
    if text <= 1.0 {
        look(phone, what, false);
        return;
    }
    let nodes = audit::nodes(&phone.window.tree);
    let mut findings = audit::audit_unseen(&phone.window.tree, true);
    findings.retain(|finding| finding.contains(id));
    assert!(findings.is_empty(), "{what}: {findings:?}");
    let cut = audit::cut_short(&phone.window.tree, &nodes);
    let mut cut = cut.iter().filter(|index| audit::is_in(&nodes, **index, id));
    assert!(cut.next().is_none(), "{what} at {text}");
}

fn own_tile(phone: &Phone) -> String {
    format!("phone-tile-{}", phone.window.model.me().user.0)
}

#[test]
fn every_state_of_the_sheet_is_whole_at_every_size() {
    for size in SIZES {
        for scale in [1.0, 2.0] {
            let mut phone = at(quiet(), size);
            phone.window.app.theme().set_text_scale(scale);
            for state in STATES {
                opens(&mut phone, state, CameraSide::Front);
                let what = format!("{size:?} at {scale}, {state:?}");
                fits(&mut phone, scale, SHEET, &what);
                // The window over it stays to be tapped.
                let sheet = phone.in_sheet("sheet");
                assert!(sheet.1 >= safe_area(size).top, "{what}: {sheet:?}");
                if scale == 1.0 {
                    let last = phone.in_sheet(CANCEL);
                    let end = size.1 as f32 - safe_area(size).bottom;
                    assert!(last.1 + last.3 <= end + 0.5, "{what}: {last:?} under {end}");
                }
            }
        }
    }
}

#[test]
fn the_picture_has_what_the_words_and_the_buttons_leave() {
    let mut phone = at(quiet(), SIZE);
    opens(&mut phone, OwnPicture::Running, CameraSide::Front);
    assert_eq!(phone.bounds(PREVIEW).3, 380.0);
    let mut small = at(quiet(), (360, 640));
    opens(&mut small, OwnPicture::Running, CameraSide::Front);
    let before = small.bounds(PREVIEW).3;
    assert!((250.0..380.0).contains(&before), "{before}");
    // Larger words take it from the picture, down to what still shows somebody.
    small.window.app.theme().set_text_scale(1.4);
    small.settle();
    let after = small.bounds(PREVIEW).3;
    assert!(after < before && after >= 160.0, "{after} of {before}");

    let mut low = at(quiet(), (640, 360));
    opens(&mut low, OwnPicture::Running, CameraSide::Front);
    let (picture, start) = (low.in_sheet(PREVIEW), low.in_sheet(START));
    let cancel = low.in_sheet(CANCEL);
    assert!(picture.3 >= 244.0, "{picture:?}");
    let words = low.in_sheet("phone-camera-title");
    assert!(close(words.1, picture.1));
    assert!(close(picture.2, start.2) && close(start.0 - picture.0 - picture.2, 16.0));
    assert!(close(cancel.1 + cancel.3, picture.1 + picture.3));
}

#[test]
fn the_sheet_shows_what_the_camera_does() {
    let mut phone = at(quiet(), SIZE);
    let tokens = tokens(&phone);
    opens(&mut phone, OwnPicture::Starting, CameraSide::Front);
    assert!(texts(&phone, PREVIEW).contains(&"Starting the camera".to_owned()));
    assert!(phone.window.has_class(START, "dim"));
    assert!(!phone.exists(TURN) && !phone.exists("phone-camera-alone"));

    opens(&mut phone, OwnPicture::Running, CameraSide::Front);
    assert_eq!(texts(&phone, PREVIEW), ["Only you see this"]);
    assert!(has_icon(&mut phone, TURN, Icon::CameraRotate, tokens.text));
    let (picture, turn) = (phone.bounds(PREVIEW), phone.bounds(TURN));
    let alone = phone.bounds("phone-camera-alone");
    let right = picture.0 + picture.2 - turn.0 - turn.2;
    let under = |part: (f32, f32, f32, f32)| picture.1 + picture.3 - part.1 - part.3;
    assert_eq!((right, under(turn), turn.2, turn.3), (8.0, 8.0, 44.0, 44.0));
    assert_eq!(
        (alone.0 - picture.0, under(alone), alone.3),
        (8.0, 8.0, 28.0)
    );
    let shown = |phone: &Phone| own_picture(phone).0.opacity;
    assert_eq!(shown(&phone), 1.0);
    phone.change(|state| state.me.own_camera.turning = true);
    assert_eq!(shown(&phone), 0.5);
    assert!(phone.window.has_class(TURN, "dim") && phone.window.has_class(START, "dim"));

    for state in [OwnPicture::Refused, OwnPicture::Failed] {
        opens(&mut phone, state, CameraSide::Front);
        assert!(has_icon(&mut phone, SHEET, Icon::CameraOff, tokens.idle));
        assert!(videos(&phone).is_empty() && phone.exists(CANCEL));
    }
}

#[test]
fn the_last_picture_of_a_camera_that_failed_is_not_shown_again() {
    let mut phone = at(quiet(), SIZE);
    opens(&mut phone, OwnPicture::Running, CameraSide::Front);
    // Its surface stays: only the camera that comes next takes its place.
    for picture in [OwnPicture::Failed, OwnPicture::Starting] {
        phone.change(|state| state.me.own_camera.picture = picture);
        assert!(videos(&phone).is_empty(), "{picture:?}");
    }
    assert!(phone.exists("phone-camera-opening") && phone.window.has_class(START, "dim"));
    phone.change(|state| state.me.own_camera.picture = OwnPicture::Running);
    assert_eq!(own_picture(&phone).0.opacity, 1.0);
}

#[test]
fn the_picture_of_a_camera_that_is_turned_is_fainter_and_still_a_mirror() {
    let state = || on(quiet(), CameraSide::Front);
    for mut phone in [at(state(), SIZE), lists(state())] {
        films(&mut phone);
        for (turning, opacity) in [(false, 1.0), (true, 0.5), (false, 1.0)] {
            phone.change(|state| state.me.own_camera.turning = turning);
            let (quad, _, is_mirror) = own_picture(&phone);
            assert_eq!((quad.opacity, is_mirror), (opacity, true));
        }
    }
}

#[test]
fn only_the_front_camera_is_a_mirror_and_it_is_cut_where_it_lies() {
    let state = |side| on(quiet(), side);
    for (side, is_mirror) in [(CameraSide::Front, true), (CameraSide::Back, false)] {
        let mut sheet = at(quiet(), SIZE);
        opens(&mut sheet, OwnPicture::Running, side);
        let mut tile = at(state(side), SIZE);
        films(&mut tile);
        let mut strip = lists(state(side));
        films(&mut strip);
        let places = [
            (sheet.in_sheet(PREVIEW), RADIUS_BLOCK),
            (tile.bounds(&own_tile(&tile)), RADIUS_BLOCK),
            (strip.bounds("phone-strip-own"), RADIUS_CONTROL),
        ];
        for (phone, (place, radius)) in [sheet, tile, strip].iter().zip(places) {
            let (quad, picture, mirrored) = own_picture(phone);
            assert_eq!(mirrored, is_mirror, "{side:?} {place:?}");
            let found = [picture.0, picture.1, picture.2, picture.3];
            let wanted = [place.0, place.1, place.2, place.3];
            assert!(common::all_close(&found, &wanted), "{found:?} {wanted:?}");
            assert!(quad.clip.active, "{place:?}");
            let corner = quad.clip.rounded.iter().flatten().any(|clip| {
                // Inside of its border.
                (radius - 2.0..=radius).contains(&clip.radius.top_left)
            });
            assert!(corner, "{place:?}");
        }
    }
}

#[test]
fn the_picture_stays_while_the_sheet_goes_down() {
    let mut phone = at(quiet(), SIZE);
    phone.with_motion();
    opens(&mut phone, OwnPicture::Running, CameraSide::Front);
    phone.begin(|state| state.camera_menu = None);
    phone.window.model.set_camera_preview_surface(None);
    phone.advance(0);
    phone.advance(60);
    assert_eq!(videos(&phone).len(), 1, "it does not turn black");
    phone.settle();
    assert!(!phone.exists(SHEET) && videos(&phone).is_empty());
    // The next time it does not begin with the last picture.
    opens(&mut phone, OwnPicture::Starting, CameraSide::Front);
    assert!(videos(&phone).is_empty());
}

#[test]
fn the_own_tile_is_the_live_picture_with_what_the_user_does() {
    let mut phone = at(on(quiet(), CameraSide::Front), SIZE);
    let (tokens, tile) = (tokens(&phone), own_tile(&phone));
    let me = phone.window.model.me().user;
    phone.change(|state| acts(state, me, RoomActivity::Listening));
    // No picture yet.
    assert!(has_icon(&mut phone, &tile, Icon::Camera, tokens.accent));
    assert!(videos(&phone).is_empty() && !phone.exists("phone-tile-turn"));
    films(&mut phone);
    assert_eq!(texts(&phone, &tile), ["You"]);
    assert!(!has_icon(&mut phone, &tile, Icon::Camera, tokens.accent));
    let (place, turn) = (phone.bounds(&tile), phone.bounds("phone-tile-turn"));
    let right = place.0 + place.2 - turn.0 - turn.2;
    // 36 of its 44 are drawn, 6 from the edges.
    assert_eq!(
        (right, turn.1 - place.1, turn.2, turn.3),
        (2.0, 2.0, 44.0, 44.0)
    );
    for (activity, sign, color) in [
        (RoomActivity::Speaking, Icon::Speaking, tokens.accent),
        (RoomActivity::SharingScreen, Icon::Sharing, tokens.accent),
        (RoomActivity::Muted, Icon::MicOff, tokens.text_muted),
        (RoomActivity::Deafened, Icon::SpeakerOff, tokens.text_muted),
    ] {
        phone.change(|state| acts(state, me, activity));
        let chip = format!("{tile}-chip");
        assert!(has_icon(&mut phone, &chip, sign, color), "{activity:?}");
    }
    for activity in [RoomActivity::Speaking, RoomActivity::Listening] {
        phone.change(|state| acts(state, me, activity));
        let video = phone.window.tree.painted_quads();
        let over = video
            .iter()
            .position(|quad| quad.transform.a < 0.0)
            .unwrap();
        let lit = tokens.block_lit.border;
        let edged = video[over..].iter().any(|quad| {
            let border = quad.border.as_ref().and_then(|border| border.top);
            border.is_some_and(|line| line.color == lit)
                && (quad.x, quad.y, quad.width, quad.height) == place
        });
        assert_eq!(edged, activity == RoomActivity::Speaking, "{activity:?}");
    }
}

#[test]
fn the_strip_says_that_the_camera_is_on() {
    let plain = lists(quiet()).window.text("phone-strip-place");
    for size in SIZES {
        for scale in [1.0, 2.0] {
            let mut phone = lists_at(on(quiet(), CameraSide::Front), size);
            phone.window.app.theme().set_text_scale(scale);
            films(&mut phone);
            fits(
                &mut phone,
                scale,
                "phone-strip-camera",
                &format!("{size:?}"),
            );
            let is_low = size.1 < 480;
            assert_eq!(phone.exists("phone-strip-own"), !is_low, "{size:?}");
            assert_eq!(videos(&phone).len(), usize::from(!is_low), "{size:?}");
            let (camera, mic) = (
                phone.bounds("phone-strip-camera"),
                phone.bounds("phone-strip-mic"),
            );
            assert!(close(mic.0 - camera.0 - camera.2, 12.0) && close(camera.1, mic.1));
        }
    }
    let mut phone = lists(on(quiet(), CameraSide::Front));
    let tokens = tokens(&phone);
    films(&mut phone);
    let strip = phone.bounds("phone-voice-strip");
    let own = phone.bounds("phone-strip-own");
    assert_eq!((own.0 - strip.0, own.2, own.3), (8.0, 44.0, 44.0));
    assert_eq!(phone.window.text("phone-strip-place"), "Camera is on");
    assert_eq!(ink(&mut phone, "phone-strip-place"), [tokens.accent]);
    assert!(is_surface(
        &mut phone,
        "phone-strip-camera",
        tokens.control_lit,
        RADIUS_CONTROL
    ));
    // What is wrong with the voice comes first.
    phone.change(|state| state.me.room.as_mut().unwrap().unheard = true);
    assert_eq!(
        phone.window.text("phone-strip-place"),
        "Nobody hears you yet"
    );
    phone.change(|state| {
        state.me.room.as_mut().unwrap().unheard = false;
        state.me.streams.camera = false;
    });
    assert_eq!(phone.window.text("phone-strip-place"), plain);
    assert!(!phone.exists("phone-strip-camera") && !phone.exists("phone-strip-own"));
}

#[test]
fn the_strip_shows_the_camera_of_a_room_in_another_party() {
    let mut state = on(quiet(), CameraSide::Front);
    state.me.room.as_mut().unwrap().party = Some("Elsewhere".to_owned());
    state.me.voice_user = parties_ui::model::UserId(state.me.user.0 + 40);
    let mut phone = lists(state);
    films(&mut phone);
    assert!(own_picture(&phone).2);
}

#[test]
fn the_controls_hold_four_buttons_at_every_size() {
    for size in SIZES {
        for scale in [1.0, 1.25] {
            let mut phone = at(on(quiet(), CameraSide::Front), size);
            phone.window.app.theme().set_text_scale(scale);
            films(&mut phone);
            fits(&mut phone, scale, "phone-camera", &format!("{size:?}"));
            let wide = ["phone-mic", "phone-sound", "phone-camera", "phone-leave"]
                .map(|id| phone.bounds(id).2);
            assert!(wide.iter().all(|width| close(*width, wide[0])), "{wide:?}");
        }
    }
    let mut phone = at(on(quiet(), CameraSide::Front), SIZE);
    let tokens = tokens(&phone);
    let is = |phone: &mut Phone, surface: Surface, color| {
        is_surface(phone, "phone-camera", surface, RADIUS_CONTROL)
            && has_icon(phone, "phone-camera", Icon::Camera, color)
    };
    assert!(is(&mut phone, tokens.control_lit, tokens.accent));
    phone.change(|state| state.me.streams.camera = false);
    assert!(is(&mut phone, tokens.control, tokens.text));
    lose(&mut phone);
    assert!(phone.window.has_class("phone-camera", "dim"));
}

#[test]
fn the_own_camera_stands_clear_of_the_other_parts_of_a_filled_stream() {
    for size in SIZES {
        let mut state = on(watched(), CameraSide::Front);
        state.me.own_camera = seen_from(CameraSide::Front);
        let mut phone = fill(state, size);
        let tokens = tokens(&phone);
        let own = phone.bounds("phone-stream-own-camera");
        assert_eq!((own.2, own.3), (44.0, 44.0));
        let mic = phone.bounds("phone-stream-mic");
        assert!(
            close(own.1, mic.1) && close(mic.0 - own.0, 52.0),
            "{size:?}"
        );
        let id = "phone-stream-own-camera";
        assert!(has_icon(&mut phone, id, Icon::Camera, tokens.accent));
        for other in ids(&phone, "phone-stream-speaker") {
            let other = phone.bounds(&other);
            assert!(is_apart(own, other), "{size:?}: {other:?}");
        }
    }
}

#[test]
fn a_sheet_that_is_turned_keeps_its_picture() {
    let mut phone = at(quiet(), SIZE);
    opens(&mut phone, OwnPicture::Running, CameraSide::Front);
    phone.window.tree.resize(844, 390);
    phone.safe_area(safe_area((844, 390)));
    assert!(own_picture(&phone).2);
    let (picture, start) = (phone.in_sheet(PREVIEW), phone.in_sheet(START));
    assert!(start.0 > picture.0 + picture.2, "side by side");
    preview(&mut phone, false);
    assert!(phone.window.has_class(START, "dim"));
}
