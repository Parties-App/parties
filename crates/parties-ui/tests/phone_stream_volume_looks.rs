//! How the volume of the watched stream looks on the phone and moves, and that
//! it fits every window.

mod common;

use common::{
    audit,
    looks::{SIZES, cut, has_icon, ink, is_surface, look, restless, safe_area},
    phone::{Phone, SIZE},
    room::{fill, is_apart, tap, watched, with_camera},
    volume::{
        Area, BESIDE, BUTTON, MUTE, OPEN, SLIDER, VALUE, both, filled_part, is_folded, is_seen,
        on_stage, open, right, slide, tokens,
    },
};
use lurq::layout::quad::QuadContent;
use parties_ui::{
    components::icon::Icon,
    fixtures,
    model::{CameraInset, Corner},
    theme::tokens::RADIUS_CONTROL,
};

// --- How it looks ---

#[test]
fn it_opens_out_of_its_button_as_it_is_drawn() {
    for (mut phone, is_filled) in both(&watched(), SIZE) {
        let tokens = tokens(&phone);
        let (beside, side) = if is_filled {
            ("phone-stream-shrink", 12.0)
        } else {
            ("phone-stream-fill", phone.bounds("phone-stage").0 + 8.0)
        };
        let next = phone.bounds(beside);
        let button = phone.bounds(BUTTON);
        assert_eq!(button, (next.0 - 52.0, next.1, 44.0, 44.0));
        assert!(has_icon(&mut phone, BUTTON, Icon::Speaker, tokens.text));
        let chip = tokens.overlay_chip;
        assert!(is_surface(&mut phone, BUTTON, chip, RADIUS_CONTROL));
        assert!(phone.exists("phone-stream-owner"));

        open(&mut phone);
        let all = phone.bounds(OPEN);
        assert_eq!(all, (side, button.1, right(button) - side, 44.0));
        assert!(is_surface(&mut phone, OPEN, chip, RADIUS_CONTROL));
        let mute = phone.bounds(MUTE);
        assert_eq!(mute, (all.0, all.1, 44.0, 44.0));
        let slider = phone.bounds(SLIDER);
        assert_eq!((slider.0, slider.3), (right(mute) + 4.0, 44.0));
        assert_eq!(right(slider), right(all) - 14.0 - 40.0 - 12.0);
        let value = right(phone.bounds(VALUE));
        assert!((value - (right(all) - 14.0)).abs() < 0.1, "{value}");
        assert_eq!(phone.window.text(VALUE), "70%");
        assert_eq!(ink(&mut phone, VALUE), [tokens.text]);
        assert_eq!(filled_part(&mut phone), tokens.accent);
        // The name of who shares gives way to it, and is back after it.
        let owner = "phone-stream-owner";
        assert!(!phone.exists(owner) || !is_seen(&mut phone, owner));
        tap(&mut phone, BESIDE);
        assert!(is_folded(&mut phone) && is_seen(&mut phone, owner));
        assert_eq!(phone.sent(), [], "it is a matter of the window");
    }
}

#[test]
fn a_wide_picture_keeps_the_name_beside_the_open_volume() {
    let mut phone = fill(watched(), (844, 390));
    open(&mut phone);
    let (all, owner) = (phone.bounds(OPEN), phone.bounds("phone-stream-owner"));
    assert_eq!(all.2, 320.0);
    assert!(right(owner) <= all.0 - 8.0 && owner.2 > 60.0);
    assert!(is_seen(&mut phone, "phone-stream-owner"));
}

#[test]
fn it_grows_out_of_the_button_to_the_left_and_folds_back() {
    let mut phone = on_stage(watched(), SIZE);
    phone.with_motion();
    let button = phone.bounds(BUTTON);
    let ground = |phone: &Phone| {
        let chip = tokens(phone).overlay_chip.fill;
        let quads = phone.window.tree.painted_quads();
        let mut chips = quads.iter().filter(|quad| {
            let is_chip = matches!(quad.content, QuadContent::Rect { color, .. } if color == chip);
            is_chip && (quad.y, quad.height) == (button.1, 44.0)
        });
        let widest = chips.find(|quad| (quad.x + quad.width - right(button)).abs() < 0.5);
        widest
            .map(|quad| quad.width)
            .expect("the chip of the volume")
    };
    phone.window.click(BUTTON);
    let mut widths = vec![ground(&phone)];
    for _ in 0..6 {
        phone.advance(50);
        widths.push(ground(&phone));
    }
    let whole = phone.bounds(OPEN).2;
    assert!(widths.is_sorted(), "{widths:?}");
    assert_eq!((widths[0], widths[6]), (44.0, whole));
    assert!(widths[1] > 44.0 && widths[1] < whole, "{widths:?}");

    phone.touch((195.0, 160.0));
    for _ in 0..4 {
        phone.advance(100);
        let now = phone.now();
        phone.window.tree.finger_tick(now);
        if !phone.exists(OPEN) {
            break;
        }
    }
    phone.window.pass();
    phone.advance(50);
    let folding = ground(&phone);
    assert!(folding > 44.0 && folding < whole, "{folding}");
    phone.advance(400);
    assert_eq!(ground(&phone), 44.0);
    assert_eq!(restless(&mut phone), 0);
}

#[test]
fn with_less_motion_it_fades_where_it_stands() {
    let mut phone = on_stage(watched(), SIZE);
    phone.still_system();
    let button = phone.bounds(BUTTON);
    phone.window.click(BUTTON);
    for _ in 0..8 {
        let chip = tokens(&phone).overlay_chip.fill;
        let whole = phone.bounds(OPEN);
        let quads = phone.window.tree.painted_quads();
        let mut chips = 0;
        for quad in quads.iter().filter(|quad| quad.y == button.1) {
            if matches!(quad.content, QuadContent::Rect { color, .. } if color == chip) {
                let place = (quad.x, quad.y, quad.width, quad.height);
                let ends = right(place);
                assert!(
                    place == whole || quad.width == 44.0,
                    "{place:?}, ends at {ends}"
                );
                if right(place) == right(whole) {
                    chips += 1;
                }
            }
        }
        assert!(chips > 0, "the chip of the volume is painted");
        phone.advance(30);
    }
}

// --- Every size ---

/// The parts that lie on the picture and are there.
fn on_picture(phone: &mut Phone) -> Vec<(&'static str, Area)> {
    let ids = [
        "phone-stream-close",
        "phone-stream-fill",
        "phone-stream-shrink",
        "phone-stream-owner",
        "phone-stream-camera",
        "phone-stream-mic",
        "phone-stream-sound",
        "phone-camera-inset",
        BUTTON,
        OPEN,
    ];
    let mut there = Vec::new();
    for id in ids {
        if phone.exists(id) && (id != "phone-stream-owner" || is_seen(phone, id)) {
            there.push((id, phone.bounds(id)));
        }
    }
    there
}

fn stand_apart(phone: &mut Phone, area: Area, what: &str) {
    let there = on_picture(phone);
    for (index, (id, place)) in there.iter().enumerate() {
        assert!(
            place.0 >= area.0
                && place.1 >= area.1
                && right(*place) <= right(area)
                && place.1 + place.3 <= area.1 + area.3,
            "{what}: {id} at {place:?} is out of {area:?}"
        );
        for (other, its) in &there[index + 1..] {
            assert!(is_apart(*place, *its), "{what}: {id} and {other}");
        }
    }
}

/// Looks at the window, and with larger texts at the volume in it alone: the
/// rest of the page does not grow with them.
fn fits(phone: &mut Phone, text: f32, what: &str) {
    if text <= 1.0 {
        look(phone, what, true);
        return;
    }
    let mut findings = audit::audit_unseen(&phone.window.tree, true);
    findings.retain(|finding| finding.contains(BUTTON) || finding.contains(MUTE));
    assert!(findings.is_empty(), "{what}: {findings:?}");
}

#[test]
fn it_fits_every_window_clear_of_everything() {
    for size in SIZES {
        for (text, is_away) in [(1.0, false), (1.0, true), (2.0, false), (2.0, true)] {
            let mut state = fixtures::with_long_names(with_camera());
            let camera = state.stream_view.as_mut().unwrap().camera.as_mut();
            camera.unwrap().hidden = is_away;
            for (mut phone, is_filled) in both(&state, size) {
                let what = format!("{size:?}, text {text}, camera away {is_away}, {is_filled}");
                phone.window.app.theme().set_text_scale(text);
                phone.advance(100);
                let area = if is_filled {
                    let safe = safe_area(size);
                    let (width, height) = (size.0 as f32, size.1 as f32);
                    let end = height - safe.bottom - safe.top;
                    (safe.left, safe.top, width - safe.left - safe.right, end)
                } else {
                    phone.bounds("phone-stage")
                };
                stand_apart(&mut phone, area, &what);
                fits(&mut phone, text, &what);
                open(&mut phone);
                stand_apart(&mut phone, area, &what);
                fits(&mut phone, text, &what);
                slide(&mut phone, 0.1, 1.5);
                phone.advance(100);
                if phone.exists(VALUE) {
                    assert_eq!(phone.window.text(VALUE), "200%", "{what}");
                    let is_whole = !cut(&phone).contains(&"200%".to_owned());
                    let (value, all) = (phone.bounds(VALUE), phone.bounds(OPEN));
                    assert!(is_whole, "{what}: {value:?} in {all:?}");
                    assert!(is_apart(value, phone.bounds(SLIDER)), "{what}");
                    assert!(right(value) <= right(all), "{what}");
                }
                // Larger texts take of it, and leave what a finger needs.
                let least = if text > 1.0 { 44.0 } else { 69.0 };
                let slider = phone.bounds(SLIDER).2;
                assert!(slider >= least, "{what}: {slider}");
            }
        }
    }
}

/// With a line over the controls of a low window the stage is as low as it
/// gets.
#[test]
fn the_lowest_stage_has_room_for_it_and_none_for_the_name() {
    let mut held = with_camera();
    held.me.server_muted = true;
    let mut away = held.clone();
    let camera = away.stream_view.as_mut().unwrap().camera.as_mut();
    camera.unwrap().hidden = true;
    let states = [
        ("nobody hears the user", fixtures::unheard(with_camera())),
        ("held by a moderator", held),
        ("the camera is away", away),
    ];
    for (what, state) in states {
        let mut phone = on_stage(state, (640, 360));
        let stage = phone.bounds("phone-stage");
        assert_eq!((stage.2, stage.3), (199.0, 112.0), "{what}");
        assert!(phone.exists(BUTTON) && !phone.exists("phone-stream-owner"));
        stand_apart(&mut phone, stage, what);
        look(&mut phone, what, false);
        open(&mut phone);
        assert_eq!(phone.bounds(OPEN).2, 131.0, "{what}");
        assert_eq!(phone.bounds(SLIDER).2, 69.0, "{what}");
        assert!(!phone.exists(VALUE), "{what}");
        stand_apart(&mut phone, stage, what);
        look(&mut phone, what, false);
    }
    // Without the volume there is room for it.
    let mut silent = fixtures::unheard(watched());
    silent.stream_view.as_mut().unwrap().has_sound = false;
    let mut phone = on_stage(silent, (640, 360));
    assert_eq!(phone.bounds("phone-stage").2, 199.0);
    assert!(phone.exists("phone-stream-owner"));
}

#[test]
fn the_small_camera_is_clear_of_it_in_every_corner_and_does_not_move() {
    for size in [SIZE, (360, 640), (844, 390)] {
        for corner in Corner::ALL {
            let mut state = with_camera();
            state.stream_view.as_mut().unwrap().camera = Some(CameraInset {
                hidden: false,
                corner,
            });
            let mut phone = on_stage(state, size);
            let stage = phone.bounds("phone-stage");
            let camera = phone.bounds("phone-camera-inset");
            let below = stage.1 + stage.3 - camera.1 - camera.3;
            assert!(below >= 60.0, "{size:?}, {corner:?}: {below}");
            open(&mut phone);
            assert_eq!(phone.bounds("phone-camera-inset"), camera, "{corner:?}");
            assert!(is_apart(phone.bounds(OPEN), camera), "{corner:?}");
        }
    }
    // Without sound it has the lower edge for itself again, but for the name.
    let mut state = with_camera();
    let view = state.stream_view.as_mut().unwrap();
    view.has_sound = false;
    view.camera = Some(CameraInset {
        hidden: false,
        corner: Corner::BottomLeft,
    });
    let mut phone = on_stage(state, SIZE);
    let (stage, camera) = (
        phone.bounds("phone-stage"),
        phone.bounds("phone-camera-inset"),
    );
    assert_eq!(stage.1 + stage.3 - camera.1 - camera.3, 44.0);
}
