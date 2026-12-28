//! Headless tests of a stream in a window of its own: what the main window
//! shows in its place, what the other window draws, and how the two follow
//! one state.
//!
//! No window opens. The second window is a second tree on the same view
//! model, as the shell mounts it; that it stays above the other windows
//! and takes no focus as it opens is the toolkit's, that it keeps its
//! proportions while an edge is dragged is the platform's, and what the
//! platform is told is checked here.

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{
    Harness, SCREEN, close,
    own_window::{MAIN, SIZE, Window, pictures},
};
use lurq::images::StreamingImage;
use parties_ui::{
    Command,
    components::pop_out::{HoldShape, PopOutProps},
    fixtures::{self, Pictures},
    model::{PopOutPlace, Proportions, ShellState, StreamSource, UserId},
    view_model::StreamSurface,
};

fn popped_out(shell: &Harness) -> bool {
    let watching = shell.model.snapshot().watching;
    watching.streams.iter().any(|view| view.popped_out)
}

/// A live picture of `width` by `height` for the stream `source` of ivan.
fn surface(source: StreamSource, width: u32, height: u32) -> StreamSurface {
    let luma = width as usize * height as usize;
    StreamSurface {
        owner: UserId(4),
        source,
        image: StreamingImage::new_nv12(vec![128; luma + luma / 2], width, height).image_data(),
    }
}

#[test]
fn the_button_of_the_bar_moves_the_stream_to_a_window_of_its_own() {
    let mut shell = Harness::stream();
    shell
        .model
        .set_stream_surfaces(vec![surface(StreamSource::Screen, 320, 180)]);
    shell.pass();
    assert!(!popped_out(&shell) && shell.model.popped_out().is_empty());
    assert_eq!(pictures(&shell.tree), 1, "the stream, in the main window");

    shell.click("stream-pop-out");
    assert!(popped_out(&shell) && !shell.model.popped_out().is_empty());
    // The stream is still the one on show: it is watched once, and the
    // main window says where it is instead of drawing it a second time.
    let view = shell.first_watched();
    assert_eq!((view.owner, view.source), (UserId(4), StreamSource::Screen));
    assert_eq!(
        shell.text("stream-popped-out-line"),
        "This stream is in its own window"
    );
    assert_eq!(pictures(&shell.tree), 0, "no picture in the main window");
    assert!(!shell.exists("stream-live-4-screen"));
    // Nothing that lies on the picture is left: no bar, no card, nobody's
    // chip. The people of the room stay under it.
    for id in ["stream-bar", "stream-diagnostics", "stream-view-owner"] {
        assert!(!shell.exists(id), "{id}");
    }
    assert!(shell.exists("strip-person-1"));
    // The place of the stream keeps its size, with the way back in it.
    let area = shell.bounds("stream-canvas");
    let back = shell.bounds("stream-return");
    assert!(back.0 > area.0 && back.0 + back.2 < area.0 + area.2);
    assert!(back.1 > area.1 && back.1 + back.3 < area.1 + area.3);

    // The other window draws it, alone.
    let mut window = Window::on(&shell.model);
    assert!(window.exists("stream-live-4-screen"));
    assert_eq!(window.pictures(), 1);
    assert_eq!(
        window.bounds("pop-out"),
        (0.0, 0.0, SIZE.0 as f32, SIZE.1 as f32)
    );

    // The way back.
    shell.click("stream-return");
    assert!(!popped_out(&shell));
    assert!(shell.exists("stream-live-4-screen"));
    // The pointer went to that button, and to nothing in the bar.
    assert!(!shell.exists("stream-bar"));
    shell.over_stream();
    assert!(shell.exists("stream-bar"));
    assert_eq!(pictures(&shell.tree), 1);
    // Its window has nothing left to draw: it closes.
    window.pass();
    assert_eq!(window.pictures(), 0);
    assert!(window.closed());
}

#[test]
fn a_new_picture_draws_the_window_of_the_stream_again_and_nothing_else() {
    let mut shell = Harness::with(fixtures::glass_pop_out(&Pictures::none()));
    let pixels = |grey: u8| vec![grey; 320 * 180 * 3 / 2];
    let image = StreamingImage::new_nv12(pixels(128), 320, 180);
    shell.model.set_stream_surfaces(vec![StreamSurface {
        image: image.image_data(),
        ..surface(StreamSource::Screen, 320, 180)
    }]);
    shell.pass();
    let mut window = Window::on(&shell.model);
    assert!(!window.tree.needs_redraw() && !shell.tree.needs_redraw());

    // A render of the whole window gives it its title: another one stays while
    // only the picture is rendered.
    let title = window.title();
    window.tree.window().handle().set_title("another");
    for grey in 0..3 {
        image.set_nv12(pixels(grey));
        shell.model.announce_pictures(1);
        assert!(window.tree.needs_redraw(), "picture {grey}");
        assert!(!shell.tree.needs_redraw(), "the main window has no part");
        window.pass();
        assert!(!window.tree.needs_redraw(), "at rest after {grey}");
        assert!(!window.tree.has_active_timeline(), "still after {grey}");
    }
    assert_eq!(window.title(), "another");
    window.hover();
    assert_eq!(window.title(), title);
}

#[test]
fn a_stream_cannot_be_popped_out_and_on_the_whole_screen_at_once() {
    let mut shell = Harness::stream();
    shell.click("stream-fullscreen");
    assert!(shell.model.full_screen().is_some());
    // The bar of a stream on the whole screen has no such button.
    assert!(!shell.exists("stream-pop-out"));
    // The command takes the stream out of the whole screen.
    shell.model.dispatch(Command::PopOutStream(SCREEN));
    shell.pass();
    assert!(popped_out(&shell) && !shell.model.full_screen().is_some());
    assert!(shell.exists("title-bar"));
    // Nothing is popped out when nothing is on show.
    let room = Harness::room();
    room.model.dispatch(Command::PopOutStream(SCREEN));
    assert!(room.model.snapshot().watching.is_empty());
    assert!(room.model.popped_out().is_empty());
}

#[test]
fn the_window_shows_the_stream_alone_and_two_controls_while_the_pointer_is_over_it() {
    let shell = Harness::with(fixtures::glass_pop_out(&Pictures::none()));
    shell
        .model
        .set_stream_surfaces(vec![surface(StreamSource::Screen, 320, 180)]);
    let mut window = Window::on(&shell.model);
    // The picture fills the window. Nothing of the room is around it, and
    // no control until the pointer comes.
    assert_eq!(
        window.bounds("pop-out-picture"),
        (0.0, 0.0, SIZE.0 as f32, SIZE.1 as f32)
    );
    for id in [
        "pop-out-controls",
        "stream-bar",
        "stream-view-owner",
        "stream-camera",
        "strip-person-1",
        "title-bar",
    ] {
        assert!(!window.exists(id), "{id}");
    }

    window.hover();
    let controls = window.bounds("pop-out-controls");
    let (back, close_it) = (
        window.bounds("pop-out-return"),
        window.bounds("pop-out-close"),
    );
    // At the top right, inside the window, the way back before the close.
    assert!(close(controls.0 + controls.2, SIZE.0 as f32 - 10.0));
    assert!(close(controls.1, 10.0));
    assert!(back.0 < close_it.0 && close(back.1, close_it.1));
    assert_eq!((back.2, back.3), (30.0, 30.0));

    // They stay while the pointer rests over the window, leave when it
    // leaves, and are back when it comes back.
    window
        .tree
        .tick_timers_at(Instant::now() + Duration::from_secs(60));
    window.pass();
    assert!(window.exists("pop-out-controls"));
    window.tree.mouse_leave_window();
    window.pass();
    assert!(!window.exists("pop-out-controls"));
    window.tree.mouse_move(210.0, 140.0);
    window.pass();
    assert!(window.exists("pop-out-controls"));
}

#[test]
fn the_control_of_the_window_puts_the_stream_back_into_the_main_window() {
    let mut shell = Harness::with(fixtures::glass_pop_out(&Pictures::none()));
    shell
        .model
        .set_stream_surfaces(vec![surface(StreamSource::Screen, 320, 180)]);
    shell.pass();
    let mut window = Window::on(&shell.model);
    assert!(shell.exists("stream-popped-out-line"));
    assert_eq!((pictures(&shell.tree), window.pictures()), (0, 1));

    window.hover();
    window.click("pop-out-return");
    shell.pass();
    assert!(!popped_out(&shell));
    // The stream is where it was, still watched, and drawn once again.
    assert!(!shell.model.snapshot().watching.is_empty());
    assert!(!shell.exists("stream-popped-out-line"));
    assert!(shell.exists("stream-live-4-screen"));
    assert_eq!((pictures(&shell.tree), window.pictures()), (1, 0));
    assert!(window.closed());
}

#[test]
fn the_close_control_stops_watching_the_stream() {
    let mut shell = Harness::with(fixtures::glass_pop_out(&Pictures::none()));
    let mut window = Window::on(&shell.model);
    window.hover();
    window.click("pop-out-close");
    shell.pass();
    assert!(shell.model.snapshot().watching.is_empty());
    assert!(shell.model.popped_out().is_empty());
    // The room shows its tiles again; the window draws nothing.
    assert!(!shell.exists("stream-view"));
    assert!(shell.exists("stage-stream-4"));
    assert!(window.closed());
}

#[test]
fn a_stream_that_ends_while_it_is_popped_out_takes_its_window_with_it() {
    let mut shell = Harness::with(fixtures::glass_pop_out(&Pictures::none()));
    shell
        .model
        .set_stream_surfaces(vec![surface(StreamSource::Screen, 320, 180)]);
    let mut window = Window::on(&shell.model);
    assert_eq!(window.pictures(), 1);
    assert!(!window.closed());

    // ivan stops sharing: the owner of the state says that nothing is on
    // show any more, and that the room has no such stream.
    let mut ended = fixtures::glass_room(&Pictures::none());
    for room in &mut ended.voice_rooms {
        room.streams.clear();
    }
    shell.model.apply(ended);
    shell.model.set_stream_surfaces(Vec::new());
    shell.pass();
    window.pass();
    assert!(shell.model.popped_out().is_empty());
    assert_eq!(window.pictures(), 0);
    assert!(window.closed(), "the window closes with its stream");
    // The main window is on the room, without a stream and without the
    // line that said where one was.
    assert!(!shell.exists("stream-popped-out-line") && !shell.exists("stream-view"));

    // The same when the room is left with the stream in its window.
    let mut shell = Harness::with(fixtures::glass_pop_out(&Pictures::none()));
    let mut window = Window::on(&shell.model);
    assert!(window.exists("pop-out"));
    shell.model.dispatch(Command::LeaveRoom);
    shell.pass();
    window.pass();
    assert!(shell.model.snapshot().watching.is_empty());
    assert!(window.closed());
}

/// The stream frame with ivan's camera next to his screen, popped out.
fn popped_out_with_a_camera() -> ShellState {
    let mut state = fixtures::glass_stream_camera(&Pictures::none());
    state.watching.streams[0].popped_out = true;
    state
}

#[test]
fn the_window_shows_the_screen_without_the_camera_and_the_camera_alone() {
    // The screen of a member who has a camera on: the window has the
    // screen, and no small picture; nor has the main window, which draws
    // nothing of the stream.
    let mut shell = Harness::with(popped_out_with_a_camera());
    shell.model.set_stream_surfaces(vec![
        surface(StreamSource::Screen, 320, 180),
        surface(StreamSource::Camera, 192, 144),
    ]);
    shell.pass();
    shell.pass();
    let mut window = Window::on(&shell.model);
    window.pass();
    assert!(window.exists("stream-live-4-screen"));
    assert!(!window.exists("stream-camera") && !window.exists("stream-live-4-camera"));
    assert_eq!(window.pictures(), 1);
    assert!(!shell.exists("stream-camera") && !shell.exists("stream-camera-toggle"));
    assert_eq!(pictures(&shell.tree), 0);

    // Back in the main window, the camera is in its corner again.
    shell.model.dispatch(Command::ReturnStream(SCREEN));
    shell.pass();
    shell.pass();
    assert!(shell.exists("stream-camera"));

    // The camera watched as a stream of its own goes to the window alone.
    shell
        .model
        .dispatch(Command::WatchStream(UserId(4), StreamSource::Camera));
    let camera = (UserId(4), StreamSource::Camera);
    shell.model.dispatch(Command::PopOutStream(camera));
    shell.pass();
    let mut window = Window::on(&shell.model);
    assert!(window.exists("stream-live-4-camera"));
    assert!(!window.exists("stream-live-4-screen"));
    assert_eq!(window.pictures(), 1);
}

#[test]
fn another_stream_opened_from_the_room_comes_beside_the_window() {
    // Sara shares a screen too.
    let mut state = fixtures::glass_pop_out(&Pictures::none());
    let room = &mut state.voice_rooms[0];
    let mut second = room.streams[0].clone();
    second.owner = UserId(3);
    room.streams.push(second);
    let mut shell = Harness::with(state);
    let mut window = Window::on(&shell.model);

    shell
        .model
        .dispatch(Command::WatchStream(UserId(3), StreamSource::Screen));
    shell.pass();
    window.pass();
    // It comes on the canvas, and the window keeps the stream it has.
    let sara = (UserId(3), StreamSource::Screen);
    assert_eq!(shell.model.canvas(), [sara]);
    assert_eq!(shell.model.popped_out(), [SCREEN]);
    assert!(!shell.exists("stream-popped-out-line"));
    assert!(window.exists("pop-out"));
}

#[test]
fn the_window_can_be_moved_by_its_picture_and_resized_by_every_edge() {
    let shell = Harness::with(fixtures::glass_pop_out(&Pictures::none()));
    let mut window = Window::on(&shell.model);
    let (wide, high) = (SIZE.0 as f32, SIZE.1 as f32);
    // A zone along each edge and a square in each corner, which together
    // run round the whole window.
    for (id, expected) in [
        ("pop-out-edge-left", (0.0, 12.0, 6.0, high - 24.0)),
        ("pop-out-edge-right", (wide - 6.0, 12.0, 6.0, high - 24.0)),
        ("pop-out-edge-top", (12.0, 0.0, wide - 24.0, 6.0)),
        ("pop-out-edge-bottom", (12.0, high - 6.0, wide - 24.0, 6.0)),
        ("pop-out-edge-topleft", (0.0, 0.0, 12.0, 12.0)),
        ("pop-out-edge-topright", (wide - 12.0, 0.0, 12.0, 12.0)),
        ("pop-out-edge-bottomleft", (0.0, high - 12.0, 12.0, 12.0)),
        (
            "pop-out-edge-bottomright",
            (wide - 12.0, high - 12.0, 12.0, 12.0),
        ),
    ] {
        assert_eq!(window.bounds(id), expected, "{id}");
    }
    // They follow the window.
    window.tree.resize(640, 360);
    window.pass();
    assert_eq!(
        window.bounds("pop-out-edge-bottomright"),
        (628.0, 348.0, 12.0, 12.0)
    );
    // A press on a control is not a press on the picture: it does not
    // start to move the window, and it does what the control is for.
    window.hover();
    window.click("pop-out-return");
    assert!(!popped_out(&shell));
}

#[test]
fn the_platform_is_told_the_proportions_of_the_picture_until_it_holds_the_window() {
    let shell = Harness::with(fixtures::glass_pop_out(&Pictures::none()));
    // The platform holds the window at the third asking.
    let told: Arc<Mutex<Vec<Proportions>>> = Arc::default();
    let hold_shape: HoldShape = {
        let told = Arc::clone(&told);
        Arc::new(move |window, proportions| {
            assert_eq!(window, None, "the system has made no window here");
            let mut told = told.lock().expect("a list");
            told.push(proportions);
            told.len() >= 3
        })
    };
    let props = PopOutProps {
        hold_shape: Some(hold_shape),
        ..PopOutProps::plain(shell.model.clone(), SCREEN)
    };
    let mut window = Window::with(props, None);
    let told = move || told.lock().expect("a list").clone();
    for _ in 0..6 {
        window.pass();
    }
    // Asked in each frame until it holds the window, and not again: 16 to
    // 9 while no picture has arrived.
    assert_eq!(told(), [Proportions::default(); 3]);
    assert!(
        !window.tree.has_active_timeline(),
        "no frame is drawn for a window that is held"
    );

    // The first picture has another shape: the platform is told, once.
    shell
        .model
        .set_stream_surfaces(vec![surface(StreamSource::Screen, 640, 480)]);
    for _ in 0..4 {
        window.pass();
    }
    let all = told();
    assert_eq!(all.len(), 4, "{all:?}");
    assert_eq!(all[3], Proportions::of(640, 480));
}

#[test]
fn the_place_of_the_window_is_remembered_while_the_client_runs() {
    let shell = Harness::with(fixtures::glass_pop_out(&Pictures::none()));
    let model = &shell.model;
    // Nothing before a window was open.
    assert_eq!(model.last_own_window(), None);
    // A window nobody opened for the stream (this tree) remembers nothing.
    let mut window = Window::on(model);
    window.pass();
    assert_eq!(model.last_own_window(), None);
    drop(window);

    // The first is placed inside the corner of the main window.
    let first = PopOutPlace::first(
        MAIN,
        Proportions::default(),
        PopOutPlace::WIDTH,
        PopOutPlace::INSET,
    );
    let corner = PopOutPlace {
        x: 1440 - 480 - 24,
        y: 900 - 270 - 24,
        width: 480,
        height: 270,
    };
    assert_eq!(first, corner);
    let mut window = Window::opened(model).remove(0);
    assert_eq!(window.place(), first);
    // Clones of the model are one model: the other window sees it.
    assert_eq!(model.clone().last_own_window(), Some(first));

    // The user drags it elsewhere, and makes it larger.
    window.tree.set_window_position(40, -700);
    window.pass();
    let dragged = PopOutPlace {
        x: 40,
        y: -700,
        ..first
    };
    assert_eq!(model.last_own_window(), Some(dragged));
    window.tree.resize(640, 360);
    window.pass();
    let moved = PopOutPlace {
        width: 640,
        height: 360,
        ..dragged
    };
    assert_eq!(model.place_of_own_window(SCREEN), Some(moved));
    // The stream goes back into the main window, and its window with it:
    // the place stays for the next one, which opens there.
    model.dispatch(Command::ReturnStream(SCREEN));
    window.pass();
    assert!(window.closed() && Window::opened(model).is_empty());
    model.dispatch(Command::PopOutStream(SCREEN));
    assert_eq!(Window::opened(model).remove(0).place(), moved);
}
