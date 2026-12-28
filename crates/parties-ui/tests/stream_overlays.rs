//! Headless tests of what lies on a stream that is watched in the window:
//! who shares it and the bar of controls are there while the pointer is
//! over the picture, or the keyboard in the bar, and what was asked for
//! stays without either. Over the smallest window and a usual one.

mod common;

use common::{HEIGHT, Harness, SCREEN, WIDTH, audit, on_cell, presses::settle};
use lurq::{app::events::MouseButton, core::NodeId, images::StreamingImage};
use parties_ui::{
    Command,
    fixtures::{self, Pictures},
    model::{ShellState, StreamSource, UserId},
    theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
    view_model::{ShellModel, StreamSurface},
};

const SIZES: [(u32, u32); 2] = [(WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT), (WIDTH, HEIGHT)];

/// What comes and goes.
const COMES: [&str; 2] = ["stream-view-owner", "stream-bar"];

/// ivan's screen with his camera in a corner, and the diagnostics card open.
fn state() -> ShellState {
    let mut state = fixtures::glass_stream_camera(&Pictures::none());
    let view = state.watching.streams.first_mut().expect("on show");
    view.diagnostics_open = true;
    state
}

/// The window on `state` at `size`, which the pointer never was in.
fn opened(state: ShellState, size: (u32, u32)) -> Harness {
    let mut shell = Harness::with(state);
    shell.tree.resize(size.0, size.1);
    shell.pass();
    shell.pass();
    shell
}

fn middle(shell: &mut Harness, id: &str) -> (f32, f32) {
    let (x, y, width, height) = shell.bounds(id);
    (x + width / 2.0, y + height / 2.0)
}

/// Whether who shares and the bar are there: both or neither.
fn shown(shell: &mut Harness) -> bool {
    let there = COMES.map(|id| shell.exists(id));
    assert_eq!(there[0], there[1], "{COMES:?}: {there:?}");
    there[0]
}

/// A point of the window beside the stream: in its header.
fn beside(shell: &mut Harness) -> (f32, f32) {
    let (x, y, width, _) = shell.bounds("room-header");
    (x + width * 0.4, y + 4.0)
}

#[test]
fn who_shares_and_the_bar_are_there_while_the_pointer_is_over_the_picture() {
    for size in SIZES {
        let mut shell = opened(state(), size);
        assert!(!shown(&mut shell), "{size:?}: no pointer yet");

        // The picture, and everything that lies on it.
        shell.over_stream();
        assert!(shown(&mut shell), "{size:?}");
        for id in [
            "stream-bar",
            "stream-fullscreen",
            "stream-view-owner",
            "stream-diagnostics",
            "stream-camera",
        ] {
            let at = middle(&mut shell, id);
            shell.move_to(at);
            assert!(shown(&mut shell), "{size:?}: the pointer is on {id}");
        }
        // The very edge of it is the picture as well.
        let (x, y, width, height) = shell.bounds("stream-view");
        shell.move_to((x + width / 2.0, y + height - 1.0));
        assert!(shown(&mut shell), "{size:?}: at the lower edge");
        shell.move_to((x + width / 2.0, y + height + 2.0));
        assert!(!shown(&mut shell), "{size:?}: just under it");

        for id in ["stream-strip", "left-panel"] {
            shell.over_stream();
            assert!(shown(&mut shell));
            let at = middle(&mut shell, id);
            shell.move_to(at);
            assert!(!shown(&mut shell), "{size:?}: the pointer is on {id}");
        }

        shell.over_stream();
        assert!(shown(&mut shell));
        shell.tree.mouse_leave_window();
        shell.pass();
        assert!(!shown(&mut shell), "{size:?}: the pointer left the window");
    }
}

#[test]
fn what_was_asked_for_stays_without_the_pointer() {
    const PROBLEM: &str = "This device cannot decode H.265 right now.";
    for size in SIZES {
        let mut troubled = state();
        troubled.watching.streams[0].problem = PROBLEM.to_owned();
        for (state, stays) in [
            (state(), ["stream-diagnostics", "stream-camera"]),
            (troubled, ["stream-diagnostics", "stream-problem"]),
        ] {
            let mut shell = opened(state, size);
            let before = stays.map(|id| shell.bounds(id));
            shell.over_stream();
            assert_eq!(stays.map(|id| shell.bounds(id)), before, "{size:?}");
            let away = beside(&mut shell);
            shell.move_to(away);
            assert!(!shown(&mut shell));
            assert_eq!(stays.map(|id| shell.bounds(id)), before, "{size:?}");
        }
    }
}

/// A named element of the window: its node, its id and its place.
type Placed = (NodeId, String, audit::Rect);

/// Every named element of the window but what comes and goes.
fn stands(shell: &Harness) -> Vec<Placed> {
    let nodes = audit::nodes(&shell.tree);
    (0..nodes.len())
        .filter(|&index| {
            let mut comes = COMES.iter().chain(&["stream-chip", "stream-bar-stand-ins"]);
            !comes.any(|id| audit::is_in(&nodes, index, &on_cell(id, SCREEN)))
        })
        .filter_map(|index| {
            let node = &nodes[index];
            Some((node.node, node.id.clone()?, node.rect))
        })
        .collect()
}

#[test]
fn nothing_moves_and_no_picture_is_built_anew() {
    for size in SIZES {
        let mut shell = opened(state(), size);
        let image = |width: u32, height: u32| {
            let luma = width as usize * height as usize;
            StreamingImage::new_nv12(vec![128; luma + luma / 2], width, height)
        };
        let (screen, camera) = (image(320, 180), image(160, 90));
        let surface = |source, image: &StreamingImage| StreamSurface {
            owner: UserId(4),
            source,
            image: image.image_data(),
        };
        shell.model.set_stream_surfaces(vec![
            surface(StreamSource::Screen, &screen),
            surface(StreamSource::Camera, &camera),
        ]);
        shell.pass();
        shell.pass();
        // The nodes as well as their places: a picture that was built anew
        // is another node.
        let still = stands(&shell);
        for id in [
            "stream-live-4-screen",
            "stream-camera-live-4-screen",
            "stream-strip",
        ] {
            assert!(still.iter().any(|(_, name, _)| name == id), "{id}");
        }
        let away = beside(&mut shell);
        for _ in 0..2 {
            shell.over_stream();
            assert!(shown(&mut shell));
            assert_eq!(stands(&shell), still, "{size:?}: they came");
            shell.move_to(away);
            assert!(!shown(&mut shell));
            assert_eq!(stands(&shell), still, "{size:?}: they went");
        }
    }
}

/// How long the window moves from now on, in milliseconds, in steps of ten.
fn moves_for(shell: &mut Harness) -> u32 {
    let mut steps = 0;
    while shell.tree.has_active_timeline() {
        shell.advance(10);
        steps += 1;
        assert!(steps < 200, "it never comes to rest");
    }
    steps * 10
}

#[test]
fn they_fade_as_on_the_whole_screen() {
    use std::time::{Duration, Instant};

    use parties_ui::components::stream_view::FULLSCREEN_BAR_LINGER;

    for size in SIZES {
        let mut shell = Harness::moving(fixtures::glass_stream(&Pictures::none()));
        shell.tree.resize(size.0, size.1);
        shell.settle();
        shell.over_stream();
        let bar = shell.bounds("stream-bar");
        let drawn = |shell: &mut Harness| {
            let quads = shell.quads();
            quads
                .iter()
                .any(|quad| (quad.x, quad.y, quad.width, quad.height) == bar)
        };
        let came = moves_for(&mut shell);
        assert_eq!(
            shell.bounds("stream-bar"),
            bar,
            "it comes in where it stays"
        );

        let away = beside(&mut shell);
        shell.move_to(away);
        // It takes no input from now, and is still drawn while it fades.
        assert!(!shown(&mut shell));
        shell.advance(100);
        assert!(drawn(&mut shell), "{size:?}: fading, not gone");
        let went = 100 + moves_for(&mut shell);
        assert!(!drawn(&mut shell), "{size:?}: gone");

        shell.over_stream();
        shell.settle();
        shell.click("stream-fullscreen");
        shell.settle();
        shell
            .tree
            .tick_timers_at(Instant::now() + FULLSCREEN_BAR_LINGER + Duration::from_millis(50));
        shell.pass();
        assert!(!shell.exists("stream-bar"));
        let went_on_screen = moves_for(&mut shell);
        shell.move_to((300.0, 300.0));
        assert!(shell.exists("stream-bar"));
        let came_on_screen = moves_for(&mut shell);
        assert!(came >= 200 && went > came, "{came} ms in, {went} ms out");
        assert_eq!((came, went), (came_on_screen, went_on_screen), "{size:?}");
    }
}

fn let_go(shell: &mut Harness, at: (f32, f32)) {
    shell.tree.mouse_up(at.0, at.1, MouseButton::Left);
    shell.pass();
    shell.pass();
}

#[test]
fn they_stay_while_the_slider_is_held_outside_the_picture() {
    for size in SIZES {
        // Let go beside the picture: with another value, and with the one
        // it had when it was pressed.
        for by in [40.0, 0.0] {
            let mut shell = opened(state(), size);
            shell.over_stream();
            let from = shell.hold_the_slider();
            let volume = shell.model.stream_volume_signal(SCREEN).get_untracked();
            let (_, y) = middle(&mut shell, "stream-strip");
            shell.move_to((from.0 + 60.0, y));
            assert!(shown(&mut shell), "{size:?}: held over the strip");
            assert_ne!(
                shell.model.stream_volume_signal(SCREEN).get_untracked(),
                volume
            );
            shell.move_to((from.0 + by, y));
            assert!(shown(&mut shell));
            let_go(&mut shell, (from.0 + by, y));
            assert!(!shown(&mut shell), "{size:?}: let go {by} px on");
            let after = shell.model.stream_volume_signal(SCREEN).get_untracked();
            assert_eq!(after == volume, by == 0.0, "{size:?}: {by} px on");
        }

        // The pointer leaves the window with it.
        let mut shell = opened(state(), size);
        shell.over_stream();
        let from = shell.hold_the_slider();
        shell.tree.mouse_leave_window();
        shell.pass();
        assert!(shown(&mut shell), "{size:?}: held outside the window");
        shell.move_to((-20.0, from.1));
        assert!(shown(&mut shell), "{size:?}: still held");
        let_go(&mut shell, (-20.0, from.1));
        assert!(!shown(&mut shell), "{size:?}: let go outside the window");

        // And comes back with it.
        shell.over_stream();
        let from = shell.hold_the_slider();
        shell.tree.mouse_leave_window();
        shell.pass();
        shell.move_to(from);
        let_go(&mut shell, from);
        assert!(shown(&mut shell), "{size:?}: let go over the picture");
        let away = beside(&mut shell);
        shell.move_to(away);
        assert!(!shown(&mut shell), "{size:?}: and then it left");
    }
}

/// Every control of the bar of [`state`], from the left.
const CONTROLS: [&str; 7] = [
    "stream-back",
    "stream-mute",
    "stream-volume-slider",
    "stream-camera-toggle",
    "stream-diagnostics-toggle",
    "stream-pop-out",
    "stream-fullscreen",
];

/// Puts the keyboard on the element with `id`, as Tab would.
fn put(shell: &mut Harness, id: &str) {
    let name = shell.name(id);
    let mut element = shell
        .tree
        .get_element_by_id_mut(&name)
        .expect("the element");
    element.focus_visible();
    shell.pass();
}

#[test]
fn the_keyboard_brings_the_bar_from_both_sides_and_goes_through_all_of_it() {
    for size in SIZES {
        let mut shell = opened(state(), size);
        // Backwards, from what comes after the bar.
        put(&mut shell, "stream-camera");
        assert!(!shown(&mut shell));
        for id in CONTROLS.into_iter().rev() {
            shell.keys("Tab", true);
            assert_eq!(shell.focused().as_deref(), Some(id), "{size:?}: back to it");
            assert!(shell.ringed() && shown(&mut shell), "{size:?}: {id}");
        }
        shell.keys("Tab", true);
        assert!(!shown(&mut shell), "{size:?}: {:?}", shell.focused());
        // And forwards again, to the end and out of it.
        for id in CONTROLS {
            shell.key("Tab");
            assert_eq!(shell.focused().as_deref(), Some(id), "{size:?}: on to it");
            assert!(shell.ringed() && shown(&mut shell), "{size:?}: {id}");
        }
        shell.key("Tab");
        assert_eq!(shell.focused().as_deref(), Some("stream-camera"));
        assert!(!shown(&mut shell), "{size:?}: the keyboard left it");
    }
}

#[test]
fn the_bar_stays_while_the_keyboard_is_in_it_whatever_the_pointer_does() {
    for (size, moving) in SIZES
        .into_iter()
        .flat_map(|size| [(size, false), (size, true)])
    {
        let mut shell = Harness::on_model_in(ShellModel::new(state()), moving, size);
        settle(&mut shell);
        put(&mut shell, "stream-camera");
        shell.keys("Tab", true);
        assert!(shown(&mut shell));
        shell.over_stream();
        let away = beside(&mut shell);
        shell.move_to(away);
        shell.tree.mouse_leave_window();
        settle(&mut shell);
        assert!(shown(&mut shell), "{size:?}");
        assert_eq!(shell.focused().as_deref(), Some("stream-fullscreen"));
        // What the keyboard presses there works.
        shell.keys("Tab", true);
        shell.key("Enter");
        settle(&mut shell);
        assert!(shell.exists("stream-popped-out"), "{size:?}");
        assert_eq!(shell.focused().as_deref(), Some("stream-return"));
        // The keyboard stood for the stream there, and goes back with it.
        shell.model.dispatch(Command::ReturnStream(SCREEN));
        settle(&mut shell);
        assert!(shown(&mut shell), "{size:?}");
        assert_eq!(shell.focused().as_deref(), Some("stream-back"));
    }
}

/// The two stops that stand where the bar would be are told as what they
/// lead to: buttons, called as the controls at its ends.
#[cfg(feature = "mcp")]
#[test]
fn what_stands_in_for_the_bar_is_called_as_the_controls_at_its_ends() {
    let called = |shell: &mut Harness, id: &str| {
        let name = shell.name(id);
        let element = shell
            .tree
            .get_element_by_id_mut(&name)
            .expect("the element");
        element.description("a11y_name").expect("a name")
    };
    let mut shell = opened(state(), SIZES[0]);
    let stops = ["stream-stand-in-first", "stream-stand-in-last"];
    for node in audit::nodes(&shell.tree) {
        let is_stop = |id: &str| stops.iter().any(|stop| id == on_cell(stop, SCREEN));
        if node.id.as_deref().is_some_and(is_stop) {
            assert_eq!(node.tag, "Button", "{:?}", node.id);
        }
    }
    let stand_ins = stops.map(|id| called(&mut shell, id));
    shell.over_stream();
    let ends = ["stream-back", "stream-fullscreen"].map(|id| called(&mut shell, id));
    assert_eq!(stand_ins, ends);
}

/// Goes on with Tab until the keyboard is on the control `id` of the bar.
fn tab_to(shell: &mut Harness, id: &str) {
    for _ in 0..40 {
        shell.key("Tab");
        if shell.focused().as_deref() == Some(id) {
            return;
        }
    }
    panic!("Tab does not come to {id}");
}

/// Keys that are no way to go on, and Enter: each shows the ring of whatever
/// has the focus.
const PLAIN: [&str; 4] = ["v", "F8", "Enter", "ArrowRight"];

#[test]
fn a_press_of_the_mouse_leaves_nothing_stuck() {
    let slider = PLAIN.into_iter().chain([""]);
    let slider = slider.map(|key| ("stream-volume-slider", key));
    let buttons = [
        "stream-mute",
        "stream-camera-toggle",
        "stream-diagnostics-toggle",
    ];
    // An empty key is none.
    let pressed: Vec<_> = buttons
        .into_iter()
        .flat_map(|id| ["v", ""].map(|key| (id, key)))
        .chain(slider)
        .collect();
    for size in SIZES {
        for &(id, key) in &pressed {
            for keyboard_first in [false, true] {
                let at = format!("{size:?}: {id}, then {key:?}, Tab first: {keyboard_first}");
                let mut shell = opened(state(), size);
                shell.over_stream();
                if keyboard_first {
                    tab_to(&mut shell, id);
                }
                shell.click(id);
                if !key.is_empty() {
                    shell.key(key);
                }
                assert!(shown(&mut shell), "{at}");
                let away = beside(&mut shell);
                shell.move_to(away);
                shell.pass();
                assert!(!shown(&mut shell), "{at}");
                // Nor does a key bring it back, or a look at the picture
                // while it still fades, which finds the focus where it was.
                shell.key("v");
                assert!(!shown(&mut shell), "{at}, then another");
                shell.over_stream();
                shell.move_to(away);
                assert!(!shown(&mut shell), "{at}, over it once more");

                // The same out of the window.
                shell.over_stream();
                shell.click(id);
                if !key.is_empty() {
                    shell.key(key);
                }
                shell.tree.mouse_leave_window();
                shell.pass();
                assert!(!shown(&mut shell), "{at}, out of the window");
            }
        }
    }
}

#[test]
fn a_key_while_the_slider_is_held_leaves_nothing_stuck() {
    for size in SIZES {
        for key in PLAIN {
            let mut shell = opened(state(), size);
            shell.over_stream();
            shell.hold_the_slider();
            shell.key(key);
            let away = beside(&mut shell);
            shell.move_to(away);
            assert!(shown(&mut shell), "{size:?}: held, {key}");
            let_go(&mut shell, away);
            assert!(!shown(&mut shell), "{size:?}: let go, {key}");
        }
    }
}

#[test]
fn a_slider_that_was_pressed_goes_by_the_arrows_while_the_bar_is_there() {
    let mut shell = opened(state(), SIZES[1]);
    shell.over_stream();
    shell.click("stream-volume-slider");
    let volume = shell.model.stream_volume_signal(SCREEN).get_untracked();
    shell.key("ArrowRight");
    shell.key("ArrowRight");
    let now = shell.model.stream_volume_signal(SCREEN).get_untracked();
    assert_eq!(now, volume + 2);
    // Tab goes on from it: the keyboard is in the bar from then on.
    shell.key("Tab");
    assert_eq!(shell.focused().as_deref(), Some("stream-camera-toggle"));
    let away = beside(&mut shell);
    shell.move_to(away);
    assert!(shown(&mut shell));
}
