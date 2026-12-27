//! The user turns their own camera on, with themselves in view first, turns it
//! round, and turns it off from wherever they are.

mod common;

use common::{
    looks::ids,
    own_camera::{
        CANCEL, OTHER, PREVIEW, SHEET, START, TURN, appears, films, on, opens, own_picture, preview,
    },
    phone::{Phone, SIZE},
    room::{IVAN, PARTS, fill, lose, quiet, shared, surface, videos, watched},
    voice::{at, going, lists},
};
use parties_ui::{
    Command,
    fixtures::going_in,
    model::{CameraSide, OwnPicture, ShellState, StreamSource},
    view_model::Abilities,
};

const TOGGLE: Command = Command::ToggleStream(StreamSource::Camera);

fn page() -> Phone {
    at(quiet(), SIZE)
}

#[test]
fn nothing_is_sent_before_the_user_saw_themselves_and_said_so() {
    let mut phone = page();
    phone.press("phone-camera");
    assert_eq!(phone.sent(), [TOGGLE]);
    assert!(phone.exists(SHEET) && phone.exists("phone-camera-opening"));
    phone.tap_in_sheet(START);
    // It runs, and there is nothing to see yet.
    phone.change(|state| state.me.own_camera.picture = OwnPicture::Running);
    phone.tap_in_sheet(START);
    assert_eq!(phone.sent(), []);
    preview(&mut phone, true);
    // Another of its cameras is on the way.
    phone.change(|state| state.me.own_camera.turning = true);
    phone.tap_in_sheet(START);
    assert_eq!(phone.sent(), []);
    phone.change(|state| state.me.own_camera.turning = false);
    phone.tap_in_sheet(START);
    assert_eq!(phone.sent(), [Command::StartCamera]);
    assert!(!phone.exists(SHEET));
}

#[test]
fn every_way_out_of_the_sheet_closes_the_camera() {
    type Leaves = fn(&mut Phone);
    let ways: [(&str, Leaves); 4] = [
        ("Cancel", |phone| phone.tap_in_sheet(CANCEL)),
        ("back", |phone| assert!(phone.back())),
        ("beside", |phone| phone.tap((195.0, 60.0))),
        ("drag", |phone| {
            let (x, y, width, _) = phone.in_sheet(SHEET);
            let from = (x + width / 2.0, y + 10.0);
            phone.swipe(from, (from.0, from.1 + 500.0));
        }),
    ];
    for (way, leaves) in ways {
        for picture in [
            OwnPicture::Starting,
            OwnPicture::Running,
            OwnPicture::Failed,
        ] {
            let mut phone = page();
            opens(&mut phone, picture, CameraSide::Front);
            leaves(&mut phone);
            assert_eq!(
                phone.sent(),
                [Command::CloseCameraMenu],
                "{way}, {picture:?}"
            );
            assert!(!phone.exists(SHEET), "{way}, {picture:?}");
        }
    }
}

#[test]
fn a_camera_that_cannot_be_used_says_what_helps() {
    let mut phone = page();
    opens(&mut phone, OwnPicture::Refused, CameraSide::Front);
    assert_eq!(
        phone.window.text("phone-camera-why"),
        "Parties may not use the camera"
    );
    assert!(!phone.exists(PREVIEW) && !phone.exists(START));
    phone.tap_in_sheet("phone-camera-settings");
    assert_eq!(phone.sent(), [Command::OpenPhoneSettings]);
    assert!(!phone.exists(SHEET));

    opens(&mut phone, OwnPicture::Failed, CameraSide::Front);
    assert_eq!(
        phone.window.text("phone-camera-why"),
        "The camera could not be opened"
    );
    phone.tap_in_sheet("phone-camera-again");
    assert_eq!(phone.sent(), [Command::RefreshCameras]);
    // The same sheet goes on with the camera.
    phone.change(|state| state.me.own_camera.picture = OwnPicture::Starting);
    assert!(phone.exists("phone-camera-opening") && !phone.exists("phone-camera-why"));
}

#[test]
fn the_camera_is_turned_in_the_sheet_one_press_at_a_time() {
    let mut phone = page();
    opens(&mut phone, OwnPicture::Running, CameraSide::Front);
    phone.tap_in_sheet(TURN);
    assert_eq!(phone.sent(), [Command::SelectCamera(OTHER)]);
    // The last picture stays until there is one of the other camera.
    phone.change(|state| state.me.own_camera.turning = true);
    preview(&mut phone, false);
    assert!(own_picture(&phone).2);
    phone.tap_in_sheet(TURN);
    assert_eq!(phone.sent(), []);
    phone.change(|state| state.me.own_camera.other = None);
    assert!(!phone.exists(TURN));
}

#[test]
fn the_camera_that_is_on_is_turned_from_the_own_tile() {
    let mut phone = at(on(quiet(), CameraSide::Back), SIZE);
    films(&mut phone);
    phone.press("phone-tile-turn");
    assert_eq!(phone.sent(), [Command::TurnCamera]);
    // Beside the button the tile is no press target.
    let own = phone.window.model.me().user;
    let (x, y, _, height) = phone.bounds(&format!("phone-tile-{}", own.0));
    phone.tap((x + 20.0, y + height / 2.0));
    phone.change(|state| state.me.own_camera.turning = true);
    phone.press("phone-tile-turn");
    assert_eq!(phone.sent(), []);
    phone.change(|state| {
        state.me.own_camera.turning = false;
        state.me.own_camera.other = None;
    });
    assert!(!phone.exists("phone-tile-turn"));
}

#[test]
fn one_tap_turns_the_camera_off_wherever_it_is_lit() {
    let state = || on(quiet(), CameraSide::Front);
    let filled = fill(on(watched(), CameraSide::Front), SIZE);
    for (mut phone, id) in [
        (at(state(), SIZE), "phone-camera"),
        (lists(state()), "phone-strip-camera"),
        (filled, "phone-stream-own-camera"),
    ] {
        phone.window.click(id);
        assert_eq!(phone.sent(), [TOGGLE], "{id}");
        // As the core answers it.
        phone.change(|state| {
            state.me.streams.camera = false;
            state.camera_menu = None;
        });
        assert_eq!(phone.exists(id), id == "phone-camera", "{id}");
        assert!(!phone.exists(SHEET), "{id}");
    }
}

/// The middle of `id`, where a finger lands.
fn middle((x, y, width, height): (f32, f32, f32, f32)) -> (f32, f32) {
    (x + width / 2.0, y + height / 2.0)
}

#[test]
fn a_camera_that_is_on_goes_off_also_on_the_way_and_while_the_party_is_lost() {
    type Opens = fn(ShellState) -> Phone;
    let ways: [(Opens, &str); 2] = [
        (|state| at(state, SIZE), "phone-camera"),
        (lists, "phone-strip-camera"),
    ];
    for (open, id) in ways {
        let mut on_the_way = open(going_in(on(quiet(), CameraSide::Front)));
        assert!(!on_the_way.window.has_class(id, "dim"), "{id}");
        on_the_way.press(id);
        assert_eq!(on_the_way.sent(), [TOGGLE], "{id}");

        let mut lost = open(on(quiet(), CameraSide::Front));
        lose(&mut lost);
        lost.sent();
        lost.press(id);
        assert_eq!(lost.sent(), [TOGGLE], "{id}");
    }
}

#[test]
fn the_second_tap_of_two_does_not_turn_the_camera_on_again() {
    let mut phone = at(on(quiet(), CameraSide::Front), SIZE);
    let there = middle(phone.bounds("phone-camera"));
    let mut tapped = |after: u64| {
        phone.advance(after);
        phone.touch(there);
        phone.window.pass();
        (phone.sent(), phone.exists(SHEET))
    };
    assert_eq!(tapped(0), (vec![TOGGLE], false));
    // It went off, and the button looks as it always does then.
    assert_eq!(tapped(150), (vec![], false));
    assert_eq!(tapped(200), (vec![], false));
    assert_eq!(tapped(100), (vec![TOGGLE], true));
}

#[test]
fn nothing_is_started_by_a_tap_meant_for_what_stood_there_before() {
    type Comes = fn(&mut Phone);
    // The camera that did not open, one that takes its time, and one that could
    // not be turned to.
    let ways: [(&str, Comes); 3] = [
        ("failed", |phone| {
            opens(phone, OwnPicture::Failed, CameraSide::Front);
            phone.tap_in_sheet("phone-camera-again");
            assert_eq!(phone.sent(), [Command::RefreshCameras]);
            phone.begin(|state| state.me.own_camera.picture = OwnPicture::Starting);
            phone.advance(50);
        }),
        ("slow", |phone| {
            opens(phone, OwnPicture::Starting, CameraSide::Front);
        }),
        ("not turned", |phone| {
            opens(phone, OwnPicture::Running, CameraSide::Front);
            phone.change(|state| state.me.own_camera.turning = true);
        }),
    ];
    for (way, comes) in ways {
        let mut phone = page();
        comes(&mut phone);
        phone.begin(|state| {
            state.me.own_camera.picture = OwnPicture::Running;
            state.me.own_camera.turning = false;
        });
        appears(&mut phone);
        let start = middle(phone.in_sheet(START));
        for (wait, expected) in [
            (50, vec![]),
            (330, vec![]),
            (40, vec![Command::StartCamera]),
        ] {
            phone.advance(wait);
            phone.touch(start);
            phone.window.pass();
            assert_eq!(phone.sent(), expected, "{way}, {wait} ms later");
        }
    }
}

#[test]
fn there_is_no_button_where_no_camera_can_be_sent() {
    let mut phone = page();
    let row = |phone: &Phone| {
        ids(phone, "phone-")
            .into_iter()
            .filter(|id| {
                ["phone-mic", "phone-sound", "phone-camera", "phone-leave"].contains(&id.as_str())
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        row(&phone),
        ["phone-mic", "phone-sound", "phone-camera", "phone-leave"]
    );
    let quarter = phone.bounds("phone-mic").2;
    phone.window.model.set_abilities(Abilities {
        sends_camera: false,
        ..Abilities::ALL
    });
    phone.settle();
    assert_eq!(row(&phone), ["phone-mic", "phone-sound", "phone-leave"]);
    assert!(phone.bounds("phone-mic").2 > quarter + 20.0);
}

#[test]
fn nobody_turns_a_camera_on_without_a_room_to_send_it_to() {
    let mut lost = page();
    lose(&mut lost);
    for mut phone in [at(going(), SIZE), lost] {
        phone.press("phone-camera");
        assert_eq!(phone.sent(), []);
        assert!(phone.window.has_class("phone-camera", "dim"));
    }
}

#[test]
fn a_stream_is_watched_on_while_the_camera_is_sent() {
    let mut phone = at(watched(), SIZE);
    let stage = phone.bounds("phone-stage");
    let screen = || surface(IVAN, StreamSource::Screen, (320, 180));
    phone.change(|state| *state = on(state.clone(), CameraSide::Front));
    let me = phone.window.model.me().user;
    let own = surface(me, StreamSource::Camera, (180, 320));
    common::room::live(&mut phone, vec![screen(), own]);
    let there = videos(&phone);
    assert_eq!(there.len(), 2);
    assert_eq!(
        there.iter().filter(|quad| quad.transform.a < 0.0).count(),
        1
    );
    assert_eq!(phone.bounds("phone-stage"), stage);
    assert_eq!(phone.sent(), []);
}

#[test]
fn the_own_camera_is_neither_on_the_stage_nor_among_the_stills() {
    let mut phone = at(on(quiet(), CameraSide::Front), SIZE);
    films(&mut phone);
    assert!(!phone.exists("phone-stage"));
    let mut among = at(shared(), SIZE);
    let stills = ids(&among, "phone-still-");
    among.change(|state| *state = on(state.clone(), CameraSide::Front));
    films(&mut among);
    assert_eq!(ids(&among, "phone-still-"), stills);
}

/// What the keyboard stands on, one Tab after another, from `first` on.
fn reached(phone: &mut Phone, count: usize) -> Vec<String> {
    (0..count)
        .map(|_| {
            phone.window.key("Tab");
            phone.window.focused().unwrap_or_default()
        })
        .collect()
}

#[test]
fn the_keyboard_goes_through_the_sheet_and_back_to_the_button() {
    let mut phone = page();
    while phone.window.focused().as_deref() != Some("phone-camera") {
        phone.window.key("Tab");
    }
    phone.window.key("Enter");
    phone.settle();
    phone.change(|state| state.me.own_camera = common::own_camera::seen_from(CameraSide::Front));
    phone.change(|state| state.me.own_camera.picture = OwnPicture::Running);
    preview(&mut phone, true);
    phone.sent();
    let mut order = reached(&mut phone, 4);
    let first = order.iter().position(|id| id == TURN).expect("turning");
    order.rotate_left(first);
    order.truncate(3);
    assert_eq!(order, [TURN, START, CANCEL]);
    phone.window.key("Escape");
    phone.settle();
    assert_eq!(phone.sent(), [Command::CloseCameraMenu]);
    assert_eq!(phone.window.focused().as_deref(), Some("phone-camera"));
}

#[test]
fn the_own_camera_stands_before_the_microphone_on_a_filled_stream() {
    let mut phone = fill(on(watched(), CameraSide::Front), SIZE);
    let there = reached(&mut phone, 6);
    let place = |id: &str| there.iter().position(|there| there == id);
    let camera = place("phone-stream-own-camera").expect("it is reached");
    assert_eq!(place("phone-stream-mic"), Some(camera + 1), "{there:?}");
    // It goes with the other parts: they stay while the keyboard is in one.
    let mut phone = fill(on(watched(), CameraSide::Front), SIZE);
    phone.advance(3600);
    phone.settle();
    assert!(!phone.exists("phone-stream-own-camera"));
    assert!(PARTS.iter().all(|id| !phone.exists(id)));
}

#[cfg(feature = "mcp")]
#[test]
fn the_camera_is_said_to_who_does_not_see_it() {
    let said = |phone: &mut Phone, id: &str| {
        let element = phone.window.tree.get_element_by_id_mut(id).expect(id);
        let what = ["a11y_role", "a11y_name", "a11y_checked"];
        what.map(|what| element.description(what).unwrap_or_default().to_owned())
    };
    let state = || on(quiet(), CameraSide::Front);
    let switch = ["switch", "Your camera", "true"].map(str::to_owned);
    let mut room = at(state(), SIZE);
    films(&mut room);
    assert_eq!(said(&mut room, "phone-camera"), switch);
    assert_eq!(
        said(&mut room, "phone-tile-turn")[1],
        "Turn the camera around"
    );
    assert_eq!(said(&mut lists(state()), "phone-strip-camera"), switch);
    let mut filled = fill(on(watched(), CameraSide::Front), SIZE);
    assert_eq!(said(&mut filled, "phone-stream-own-camera"), switch);
    let mut phone = page();
    assert_eq!(said(&mut phone, "phone-camera")[2], "false");
    opens(&mut phone, OwnPicture::Running, CameraSide::Front);
    let picture = ["img", "Only you see this", ""].map(str::to_owned);
    assert_eq!(said(&mut phone, "phone-camera-picture"), picture);
    assert_eq!(said(&mut phone, TURN)[1], "Turn the camera around");
}
