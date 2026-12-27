//! Headless tests of the double click on a watched stream: it leads onto
//! the whole screen and back into the window, by the command of the button
//! of the bar. Over the smallest window and a usual one.

mod common;

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use common::{HEIGHT, Harness, SCREEN, WIDTH};
use lurq::app::events::MouseButton;
use parties_ui::{
    Command, ShellModel,
    components::stream_view::{FULLSCREEN_BAR_LINGER, PARKING_REST},
    fixtures::{self, FixtureCore, Pictures},
    model::{ShellState, StreamSource, StreamView},
    theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
};

const SIZES: [(u32, u32); 2] = [(WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT), (WIDTH, HEIGHT)];

/// Longer than the two presses of a double click may lie apart.
const TOO_LONG: Duration = Duration::from_millis(600);

/// A window that writes down what it asks for, and does it.
struct Watched {
    shell: Harness,
    asked: Arc<Mutex<Vec<Command>>>,
    /// The time the presses are made at.
    now: Instant,
}

impl Watched {
    fn new(state: ShellState, size: (u32, u32)) -> Self {
        let asked: Arc<Mutex<Vec<Command>>> = Arc::default();
        let core = Mutex::new(FixtureCore::new());
        let log = Arc::clone(&asked);
        let model = ShellModel::with_handler(
            state,
            Arc::new(move |model: &ShellModel, command: Command| {
                log.lock().expect("the list").push(command.clone());
                let mut state = model.snapshot();
                core.lock().expect("the core").handle(&mut state, command);
                model.apply(state);
            }),
        );
        let mut shell = Harness::on_model(model, false);
        shell.tree.resize(size.0, size.1);
        shell.pass();
        shell.pass();
        let mut watched = Self {
            shell,
            asked,
            now: Instant::now(),
        };
        watched.wait(Duration::ZERO);
        watched
    }

    /// Lets `time` pass for the presses that follow, and for a click that
    /// may become a double one.
    fn wait(&mut self, time: Duration) {
        self.now += time;
        self.shell.tree.set_press_clock(Some(self.now));
        self.shell.pass();
    }

    fn press(&mut self, (x, y): (f32, f32), button: MouseButton) {
        self.shell.move_to((x, y));
        self.shell.tree.mouse_down(x, y, button);
        self.shell.pass();
        self.shell.tree.mouse_up(x, y, button);
        self.shell.pass();
    }

    fn double_click(&mut self, at: (f32, f32)) {
        self.press(at, MouseButton::Left);
        self.wait(Duration::from_millis(120));
        self.press(at, MouseButton::Left);
        // The next press is no third one of these.
        self.wait(TOO_LONG);
    }

    fn on_whole_screen(&self) -> bool {
        self.shell.model.snapshot().watching.full_screen.is_some()
    }

    /// What was asked for since the last call.
    fn asked(&self) -> Vec<Command> {
        std::mem::take(&mut *self.asked.lock().expect("the list"))
    }

    /// A point of the picture on which nothing lies.
    fn picture(&mut self) -> (f32, f32) {
        let (x, y, width, height) = self.shell.bounds("stream-view");
        (x + width * 0.15, y + height * 0.5)
    }

    fn middle(&mut self, id: &str) -> (f32, f32) {
        let (x, y, width, height) = self.shell.bounds(id);
        (x + width / 2.0, y + height / 2.0)
    }
}

fn someone_elses() -> ShellState {
    fixtures::glass_stream(&Pictures::none())
}

/// The user's own share on show.
fn own() -> ShellState {
    let mut state = fixtures::glass_streams(&Pictures::none());
    state.watching.streams = someone_elses()
        .watching
        .streams
        .into_iter()
        .map(|view| StreamView {
            owner: state.me.user,
            source: StreamSource::Screen,
            has_sound: false,
            diagnostics_open: false,
            ..view
        })
        .collect();
    let room = &state.voice_rooms[0];
    let (me, source) = (state.me.user, StreamSource::Screen);
    let shares =
        |stream: &&parties_ui::model::RoomStream| stream.owner == me && stream.source == source;
    if room.streams.iter().find(shares).is_none() {
        let mut stream = room.streams[0].clone();
        (stream.owner, stream.source) = (me, source);
        state.voice_rooms[0].streams.push(stream);
    }
    state
}

#[test]
fn it_leads_onto_the_whole_screen_and_back() {
    for size in SIZES {
        for (whose, state) in [("another's", someone_elses()), ("one's own", own())] {
            let name = state.watching.streams[0].name();
            let mut window = Watched::new(state, size);
            let before = window.shell.bounds("stream-view");
            let at = window.picture();
            window.double_click(at);
            assert!(window.on_whole_screen(), "{size:?}: {whose}");
            // What the button asks for, once, and nothing else.
            assert_eq!(window.asked(), [Command::SetStreamFullscreen(Some(name))]);
            assert_eq!(
                window.shell.bounds("stream-view"),
                (0.0, 0.0, size.0 as f32, size.1 as f32)
            );

            // The pointer stands where it stood: over the picture in both.
            window.double_click(at);
            assert!(!window.on_whole_screen(), "{size:?}: {whose}, back");
            assert_eq!(window.asked(), [Command::SetStreamFullscreen(None)]);
            assert_eq!(window.shell.bounds("stream-view"), before);
            // Again, with a pointer that did not move at all.
            for on in [true, false] {
                window.double_click(at);
                assert_eq!(window.on_whole_screen(), on, "{size:?}: {whose}");
            }
            // The bar comes with the next move, for the canvas is new there.
            assert!(!window.shell.exists("stream-bar"), "{size:?}: {whose}");
            window.shell.move_to((at.0 + 1.0, at.1));
            assert!(window.shell.exists("stream-bar"), "{size:?}: {whose}");
        }
    }
}

#[test]
fn it_leaves_the_whole_screen_also_from_under_a_hidden_pointer() {
    for size in SIZES {
        let mut window = Watched::new(someone_elses(), size);
        let at = window.picture();
        window.double_click(at);
        window.shell.move_to(at);
        window
            .shell
            .tree
            .tick_timers_at(Instant::now() + FULLSCREEN_BAR_LINGER + Duration::from_millis(50));
        window.shell.pass();
        assert!(!window.shell.exists("stream-bar"));
        window.double_click(at);
        assert!(!window.on_whole_screen(), "{size:?}");
    }
}

#[test]
fn a_single_click_does_nothing() {
    for size in SIZES {
        let mut window = Watched::new(someone_elses(), size);
        let at = window.picture();
        let before = window.shell.model.snapshot();
        window.press(at, MouseButton::Left);
        assert_eq!(window.shell.model.snapshot(), before, "{size:?}: at once");
        window.wait(TOO_LONG);
        window.shell.pass();
        assert_eq!(window.shell.model.snapshot(), before, "{size:?}: later");
        // Two that lie too far apart in time, or in place, are two.
        window.press(at, MouseButton::Left);
        window.wait(Duration::from_millis(100));
        window.press((at.0 + 30.0, at.1), MouseButton::Left);
        window.wait(TOO_LONG);
        // Nor does another button double click.
        for button in [MouseButton::Right, MouseButton::Middle] {
            window.press(at, button);
            window.press(at, button);
        }
        assert_eq!(window.asked(), [], "{size:?}");
    }
}

#[test]
fn what_lies_on_the_picture_takes_no_double_click() {
    for size in SIZES {
        for whole_screen in [false, true] {
            let mut state = fixtures::glass_stream_camera(&Pictures::none());
            state.watching.full_screen = whole_screen.then_some(SCREEN);
            state.watching.streams[0].diagnostics_open = true;
            let mut window = Watched::new(state, size);
            window.shell.over_stream();
            window.shell.pass();

            let mut places = Vec::new();
            for id in ["stream-view-owner", "stream-camera", "stream-mute"] {
                places.push((id, window.middle(id)));
            }
            // On the card and on the bar beside their controls.
            let (x, y, _, _) = window.shell.bounds("stream-diagnostics");
            places.push(("stream-diagnostics", (x + 6.0, y + 6.0)));
            let (x, y, _, height) = window.shell.bounds("stream-bar");
            places.push(("stream-bar", (x + 5.0, y + height / 2.0)));
            // A switch that is pressed twice is where it was.
            places.push((
                "stream-camera-toggle",
                window.middle("stream-camera-toggle"),
            ));
            if whole_screen {
                places.push(("cursor-parking-slot", window.middle("cursor-parking-slot")));
            }
            for (id, at) in places {
                window.double_click(at);
                assert_eq!(
                    window.on_whole_screen(),
                    whole_screen,
                    "{size:?}: a double click on {id}"
                );
            }
            let toggled = window.asked();
            assert_eq!(toggled.len(), 4, "{size:?}: each press counts: {toggled:?}");
        }
    }
}

#[test]
fn a_control_of_the_bar_answers_its_press_at_once() {
    // The toolkit keeps a click back where it may become a double one.
    for size in SIZES {
        let mut window = Watched::new(someone_elses(), size);
        window.shell.over_stream();
        let at = window.middle("stream-mute");
        window.press(at, MouseButton::Left);
        assert_eq!(
            window.asked(),
            [Command::SetStreamMuted(SCREEN, true)],
            "{size:?}"
        );
    }
}

#[test]
fn a_parked_pointer_stays_parked_by_a_double_click() {
    let mut window = Watched::new(someone_elses(), (WIDTH, HEIGHT));
    let at = window.picture();
    window.double_click(at);
    let slot = window.middle("cursor-parking-slot");
    window.shell.move_to(slot);
    window
        .shell
        .tree
        .tick_timers_at(Instant::now() + PARKING_REST + Duration::from_millis(50));
    window.shell.pass();
    assert!(!window.shell.exists("stream-bar"));
    window.double_click(slot);
    assert!(window.on_whole_screen());
    assert!(!window.shell.exists("stream-bar"));
}

#[test]
fn the_place_of_a_popped_out_stream_takes_none() {
    let state = fixtures::glass_pop_out(&Pictures::none());
    let mut window = Watched::new(state, (WIDTH, HEIGHT));
    let (x, y, width, height) = window.shell.bounds("stream-canvas");
    window.double_click((x + width * 0.15, y + height * 0.5));
    assert_eq!(window.asked(), []);
}
