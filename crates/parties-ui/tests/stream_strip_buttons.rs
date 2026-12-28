//! Headless tests of the buttons on the tile of a stream in the strip: which
//! there are in every state, what they look like, what a press does on them
//! and beside them, and what they are called.

mod common;

use common::{Harness, audit::nodes, close, strip::*};
use lurq::{
    app::events::MouseButton,
    core::NodeId,
    layout::quad::QuadContent,
    node::{CursorIcon, color::Color},
};
use parties_ui::{
    Command,
    fixtures::{self, Pictures},
    model::{MAX_WATCHED, RoomStream, ShellState, StreamName, StreamSource, StreamView, UserId},
    theme::{LightId, Tokens},
};

const IVAN: StreamName = (UserId(2), StreamSource::Screen);
const SECOND_STREAM: StreamName = (UserId(4), StreamSource::Screen);
const THIRD_STREAM: StreamName = (UserId(3), StreamSource::Camera);

fn name(stream: &RoomStream) -> StreamName {
    (stream.owner, stream.source)
}

/// The id of the tile of `stream`.
fn tile((owner, source): StreamName) -> String {
    format!("strip-stream-{}-{}", owner.0, source.slug())
}

/// A room with `streams` streams, of which the first `watched` are watched,
/// the first `apart` of these in windows of their own.
fn room(streams: usize, watched: usize, apart: usize) -> ShellState {
    let mut state = strip(streams, 1);
    let view = state.watching.streams[0].clone();
    let shared = state.voice_rooms[0].streams.iter().map(name);
    let views = shared.take(watched).enumerate();
    state.watching.streams = views
        .map(|(index, (owner, source))| StreamView {
            owner,
            source,
            popped_out: index < apart,
            ..view.clone()
        })
        .collect();
    state
}

/// The tile of the stream at `index` in the room.
fn tile_at(shell: &Harness, index: usize) -> String {
    tile(name(&shell.model.snapshot().voice_rooms[0].streams[index]))
}

fn watched(shell: &Harness) -> Vec<StreamName> {
    let watching = shell.model.snapshot().watching;
    watching.streams.iter().map(StreamView::name).collect()
}

fn tokens() -> Tokens {
    Tokens::for_light(LightId::Night)
}

/// The colour of the edge of the tile `id`.
fn edge(shell: &mut Harness, id: &str) -> Color {
    colours(shell, &format!("{id}-edge")).1.expect("an edge")
}

/// The fill and the border of the element `id`.
fn colours(shell: &mut Harness, id: &str) -> (Option<Color>, Option<Color>) {
    let bounds = shell.bounds(id);
    let quads = shell.quads();
    let mut there = quads
        .iter()
        .filter(|quad| (quad.x, quad.y, quad.width, quad.height) == bounds);
    let fill = there.clone().find_map(|quad| match &quad.content {
        QuadContent::Rect { color, .. } if color.a() > 0 => Some(*color),
        _ => None,
    });
    let border = there.find_map(|quad| Some(quad.border.as_ref()?.top.as_ref()?.color));
    (fill, border)
}

fn node(shell: &Harness, id: &str) -> NodeId {
    let nodes = nodes(&shell.tree);
    let found = nodes.iter().find(|node| node.id.as_deref() == Some(id));
    found.unwrap_or_else(|| panic!("no element {id}")).node
}

// --- The states of a tile ---

/// The rows of the table "The tile of a stream in the strip" of the design:
/// what is in the middle at rest and under the pointer, and the edge then.
#[test]
fn each_state_has_its_words_its_scrim_and_its_edge() {
    let colours = tokens();
    let (rest, lit) = (colours.block.border, colours.control_lit.border);
    let hover = colours.control_hover.border;
    let full = MAX_WATCHED;
    type Row = (
        (usize, usize, usize),
        usize,
        &'static str,
        &'static [&'static str],
        [Color; 2],
    );
    let rows: [Row; 7] = [
        // Nothing on the canvas, one in its own window.
        ((3, 1, 1), 1, "", &["Watch"], [rest, hover]),
        // Others on the canvas.
        ((3, 1, 0), 1, "", &["Watch", "Add"], [rest, hover]),
        (
            (full + 1, full, 0),
            full,
            "",
            &["Watch", "Add"],
            [rest, hover],
        ),
        ((3, 2, 0), 1, "Watching", &["Stop watching"], [lit, lit]),
        (
            (3, 2, 1),
            0,
            "In its own window",
            &["Bring it back"],
            [lit, lit],
        ),
        (
            (3, 2, 2),
            0,
            "In its own window",
            &["Bring it back"],
            [lit, lit],
        ),
        // All that can be watched are in windows of their own.
        ((full + 1, full, full), full, "", &["Watch"], [rest, hover]),
    ];
    for ((streams, watched, apart), index, at_rest, pointed_at, edges) in rows {
        let mut shell = Harness::moving(room(streams, watched, apart));
        let id = tile_at(&shell, index);
        let which = format!("{watched} of {streams}, {apart} apart: {id}");
        // The last of many is out of view, where nothing is drawn.
        while !whole(&mut shell, &id) {
            wheel(&mut shell, (-400.0, 0.0));
            shell.move_to((2.0, 2.0));
        }
        shell.settle();
        let at_rest: Vec<&str> = Some(at_rest)
            .filter(|it| !it.is_empty())
            .into_iter()
            .collect();
        let scrim = format!("{id}-scrim");
        assert_eq!(words(&mut shell, &id), at_rest, "{which}, at rest");
        assert_eq!(
            shell.exists(&scrim),
            !at_rest.is_empty(),
            "{which}, at rest"
        );
        assert_eq!(edge(&mut shell, &id), edges[0], "{which}, at rest");
        over(&mut shell, &id);
        shell.settle();
        assert_eq!(words(&mut shell, &id), pointed_at, "{which}, pointed at");
        assert!(shell.exists(&scrim), "{which}, pointed at");
        assert_eq!(edge(&mut shell, &id), edges[1], "{which}, pointed at");
        shell.move_to((2.0, 2.0));
        shell.settle();
        assert_eq!(words(&mut shell, &id), at_rest, "{which}, left again");
    }
}

/// 28 high, 8 apart, in the middle of the tile, each in its colours.
#[test]
fn the_buttons_look_as_designed() {
    let colours = tokens();
    let chip = (
        Some(colours.overlay_chip.fill),
        Some(colours.control_hover.border),
    );
    let mut shell = Harness::moving(room(3, 1, 0));
    over(&mut shell, SECOND);
    shell.settle();
    let tile = shell.bounds(SECOND);
    let (watch, add) = (format!("{SECOND}-button"), format!("{SECOND}-add"));
    let (left, right) = (shell.bounds(&watch), shell.bounds(&add));
    assert_eq!((left.3, right.3), (28.0, 28.0));
    assert!(close(left.0 + left.2 + 8.0, right.0), "{left:?}, {right:?}");
    let beside = (left.0 - tile.0, tile.0 + tile.2 - right.0 - right.2);
    assert!(
        (beside.0 - beside.1).abs() <= 1.0 && beside.0 >= 8.0,
        "{beside:?}"
    );
    assert!(close(left.1 - tile.1, 44.0));
    assert_eq!(self::colours(&mut shell, &watch).0, Some(colours.accent));
    assert_eq!(self::colours(&mut shell, &add), chip);

    // The others alone in the middle.
    for (id, apart) in [(FIRST, 0), (FIRST, 1)] {
        let mut shell = Harness::moving(room(3, 2, apart));
        over(&mut shell, id);
        shell.settle();
        let (tile, button) = (shell.bounds(id), format!("{id}-button"));
        let bounds = shell.bounds(&button);
        assert_eq!(bounds.3, 28.0);
        assert!(close(bounds.0 + bounds.2 / 2.0, tile.0 + tile.2 / 2.0));
        assert_eq!(self::colours(&mut shell, &button), chip);
    }
}

/// How visible the word `word` is on the tile `id`.
fn opacity(shell: &mut Harness, id: &str, word: &str) -> f32 {
    let (x, _, width, _) = shell.bounds(id);
    let quads = shell.quads();
    let found = quads.iter().find(|quad| {
        let is_it = matches!(&quad.content, QuadContent::Text { text, .. } if text == word);
        is_it && quad.x >= x && quad.x < x + width
    });
    found
        .unwrap_or_else(|| panic!("{word} is not drawn"))
        .opacity
}

#[test]
fn a_hand_is_only_where_a_press_does_something() {
    let cursor = |state: ShellState, id: &str, at: &str| {
        let mut shell = Harness::with(state);
        over(&mut shell, id);
        if !at.is_empty() {
            let to = point(&mut shell, &format!("{id}-{at}"), (0.5, 0.5));
            shell.move_to(to);
        }
        shell.tree.cursor()
    };
    let (hand, usual) = (CursorIcon::Pointer, CursorIcon::Default);
    // Nothing on the canvas: the whole tile.
    assert_eq!(cursor(room(3, 1, 1), SECOND, ""), hand);
    // Else the buttons.
    assert_eq!(cursor(room(3, 1, 0), SECOND, ""), usual);
    assert_eq!(cursor(room(3, 1, 0), SECOND, "button"), hand);
    assert_eq!(cursor(room(3, 1, 0), SECOND, "add"), hand);
    assert_eq!(cursor(room(3, 1, 0), FIRST, ""), usual);
    assert_eq!(cursor(room(3, 1, 0), FIRST, "button"), hand);
    assert_eq!(cursor(room(3, 1, 1), FIRST, "button"), hand);
}

// --- What a press does ---

#[test]
fn watch_replaces_the_canvas_and_add_puts_one_beside_it() {
    let mut shell = Harness::with(room(3, 1, 0));
    press(&mut shell, SECOND, "add");
    assert_eq!(shell.model.canvas(), [IVAN, SECOND_STREAM]);
    press(&mut shell, CAMERA, "add");
    assert_eq!(shell.model.canvas(), [IVAN, SECOND_STREAM, THIRD_STREAM]);
    press(&mut shell, FIRST, "button");
    assert_eq!(shell.model.canvas(), [SECOND_STREAM, THIRD_STREAM]);
    // At the end, wherever its tile stands.
    press(&mut shell, FIRST, "add");
    assert_eq!(shell.model.canvas(), [SECOND_STREAM, THIRD_STREAM, IVAN]);
    press(&mut shell, FIRST, "button");
    press(&mut shell, FIRST, "button");
    assert_eq!(shell.model.canvas(), [IVAN], "Watch");
}

#[test]
fn streams_in_windows_of_their_own_stay_there_until_they_are_brought_back() {
    // Two on the canvas, one in its own window.
    let mut shell = Harness::with(room(4, 3, 1));
    let fourth = tile_at(&shell, 3);
    press(&mut shell, &fourth, "button");
    assert_eq!(shell.model.popped_out(), [IVAN]);
    let alone = shell.model.canvas();
    assert_eq!(alone.len(), 1);
    assert_eq!(tile(alone[0]), fourth);
    press(&mut shell, FIRST, "button");
    assert_eq!(shell.model.popped_out(), []);
    assert_eq!(shell.model.canvas(), [IVAN, alone[0]], "its place is kept");
}

/// Every point of the tile that is no button, close to them too.
#[test]
fn a_press_beside_the_buttons_does_nothing() {
    for (watched, apart, id) in [(1, 0, SECOND), (2, 0, FIRST), (2, 1, FIRST)] {
        let mut shell = Harness::with(room(3, watched, apart));
        over(&mut shell, id);
        let mut buttons = vec![shell.bounds(&format!("{id}-button"))];
        if shell.exists(&format!("{id}-add")) {
            buttons.push(shell.bounds(&format!("{id}-add")));
        }
        let before = shell.model.snapshot();
        let (x, y, width, height) = shell.bounds(id);
        let mut presses = 0;
        for column in 0..(width / 4.0) as usize {
            for row in 0..(height / 6.0) as usize {
                let at = (x + 2.0 + 4.0 * column as f32, y + 3.0 + 6.0 * row as f32);
                let on = |button: &(f32, f32, f32, f32)| {
                    (button.0..button.0 + button.2).contains(&at.0)
                        && (button.1..button.1 + button.3).contains(&at.1)
                };
                if buttons.iter().any(on) {
                    continue;
                }
                presses += 1;
                shell.move_to(at);
                shell.tree.mouse_down(at.0, at.1, MouseButton::Left);
                shell.tree.mouse_up(at.0, at.1, MouseButton::Left);
                shell.pass();
                assert_eq!(shell.model.snapshot(), before, "{id} at {at:?}");
            }
        }
        assert!(presses > 500, "{presses}");
    }
}

/// While nothing is on the canvas there is nothing a press could put away.
#[test]
fn with_nothing_on_the_canvas_a_press_anywhere_on_a_tile_watches_it() {
    for at in [(0.02, 0.5), (0.5, 0.5), (0.95, 0.95), (0.5, 0.05)] {
        let mut shell = Harness::with(room(3, 1, 1));
        let at = point(&mut shell, SECOND, at);
        shell.move_to(at);
        shell.tree.mouse_down(at.0, at.1, MouseButton::Left);
        shell.tree.mouse_up(at.0, at.1, MouseButton::Left);
        shell.pass();
        assert_eq!(shell.model.canvas(), [SECOND_STREAM], "{at:?}");
        assert_eq!(shell.model.popped_out(), [IVAN]);
    }
    // The one in its own window comes back by its button alone.
    let mut shell = Harness::with(room(3, 1, 1));
    over(&mut shell, FIRST);
    let at = point(&mut shell, FIRST, (0.5, 0.9));
    shell.tree.mouse_down(at.0, at.1, MouseButton::Left);
    shell.tree.mouse_up(at.0, at.1, MouseButton::Left);
    shell.pass();
    assert_eq!(shell.model.popped_out(), [IVAN]);
    press(&mut shell, FIRST, "button");
    assert_eq!(shell.model.canvas(), [IVAN]);
}

/// The second press of a double one is under another button than the first
/// was: it must not leave what was just watched, nor put away the others.
#[test]
fn the_second_press_of_a_double_one_does_nothing() {
    let twice = |shell: &mut Harness, id: &str, which: &str| {
        over(shell, id);
        let at = point(shell, &format!("{id}-{which}"), (0.5, 0.5));
        shell.move_to(at);
        for _ in 0..3 {
            shell.tree.mouse_down(at.0, at.1, MouseButton::Left);
            shell.tree.mouse_up(at.0, at.1, MouseButton::Left);
            shell.pass();
        }
        at
    };
    let mut shell = Harness::with(room(3, 1, 0));
    twice(&mut shell, SECOND, "add");
    assert_eq!(watched(&shell), [IVAN, SECOND_STREAM]);
    let mut shell = Harness::with(room(3, 2, 0));
    twice(&mut shell, FIRST, "button");
    assert_eq!(watched(&shell), [SECOND_STREAM]);
    let mut shell = Harness::with(room(3, 2, 0));
    let at = twice(&mut shell, CAMERA, "button");
    assert_eq!(watched(&shell), [THIRD_STREAM]);
    // A moment later, or after the pointer was elsewhere, it is meant.
    later(&mut shell);
    shell.click(&format!("{CAMERA}-button"));
    assert_eq!(watched(&shell), []);

    let mut shell = Harness::with(room(3, 2, 0));
    twice(&mut shell, CAMERA, "button");
    shell.move_to((at.0, at.1 - 300.0));
    over(&mut shell, CAMERA);
    shell.click(&format!("{CAMERA}-button"));
    assert_eq!(watched(&shell), []);
}

#[test]
fn the_right_button_opens_the_card_on_the_buttons_too() {
    for (watched, which) in [(1, "button"), (1, "add"), (2, "button")] {
        let mut shell = Harness::with(room(3, watched, 0));
        over(&mut shell, SECOND);
        shell.right_click(&format!("{SECOND}-{which}"));
        let card = shell.model.snapshot().profile_card.map(|card| card.user);
        assert_eq!(card, Some(UserId(4)), "{which} of {watched}");
        assert_eq!(self::watched(&shell).len(), watched);
    }
}

// --- As many as there can be ---

const FULL: &str = "You watch 8 streams. Stop one to add this.";

/// Whether the reason is on show, in a tooltip.
fn says_why(shell: &Harness) -> bool {
    let nodes = nodes(&shell.tree);
    nodes.iter().any(|node| node.text.as_deref() == Some(FULL))
}

#[test]
fn at_the_bound_add_does_nothing_and_says_why() {
    let mut shell = Harness::moving(room(MAX_WATCHED + 1, MAX_WATCHED, 2));
    let ninth = tile_at(&shell, MAX_WATCHED);
    let before = watched(&shell);
    let add = format!("{ninth}-add");
    focus(&mut shell, &format!("{ninth}-button"));
    shell.key("ArrowRight");
    shell.settle();
    // It stays a stop of the keyboard, which is told why at once.
    assert_eq!(shell.focused(), Some(add.clone()));
    assert!(says_why(&shell));
    assert!(shell.has_class(&add, "inert"));
    assert_eq!(opacity(&mut shell, &ninth, "Add"), 0.45);
    assert_eq!(opacity(&mut shell, &ninth, "Watch"), 1.0);
    for key in ["Enter", " "] {
        shell.key(key);
        assert_eq!(watched(&shell), before);
    }
    press(&mut shell, &ninth, "add");
    assert_eq!(watched(&shell), before);
    // "Watch" takes the place of what is on the canvas.
    press(&mut shell, &ninth, "button");
    let now = watched(&shell);
    assert_eq!(now[..2], before[..2], "the two apart");
    assert_eq!(
        now[2..].iter().map(|name| tile(*name)).collect::<Vec<_>>(),
        [ninth]
    );
}

#[test]
fn with_all_of_them_in_windows_of_their_own_watch_does_nothing_and_says_why() {
    let mut shell = Harness::moving(room(MAX_WATCHED + 1, MAX_WATCHED, MAX_WATCHED));
    let ninth = tile_at(&shell, MAX_WATCHED);
    let before = watched(&shell);
    let watch = format!("{ninth}-button");
    let first = tile_at(&shell, 0);
    focus(&mut shell, &format!("{first}-button"));
    shell.key("End");
    shell.settle();
    assert_eq!(shell.focused(), Some(watch.clone()));
    assert!(says_why(&shell));
    assert_eq!(opacity(&mut shell, &ninth, "Watch"), 0.45);
    shell.key("Enter");
    press(&mut shell, &ninth, "button");
    over(&mut shell, &ninth);
    let at = point(&mut shell, &ninth, (0.05, 0.5));
    shell.move_to(at);
    assert_eq!(shell.tree.cursor(), CursorIcon::Default);
    shell.tree.mouse_down(at.0, at.1, MouseButton::Left);
    shell.tree.mouse_up(at.0, at.1, MouseButton::Left);
    shell.pass();
    assert_eq!(watched(&shell), before);
    // One that is counted already can come back.
    focus(&mut shell, &format!("{first}-button"));
    assert!(!shell.has_class(&format!("{first}-button"), "inert"));
    shell.key("Enter");
    assert_eq!(shell.model.canvas(), before[..1]);
}

// --- In place ---

/// The tile, its still and its button are the same through all of it.
#[test]
fn the_words_change_and_nothing_is_built_anew() {
    let pictures = Pictures::none();
    let mut shell = Harness::moving(fixtures::glass_strip(&pictures, 3, 1));
    let parts = |shell: &Harness| {
        [
            "strip-stream-4-screen",
            "strip-still-4-screen",
            "strip-stream-4-screen-button",
        ]
        .map(|id| node(shell, id))
    };
    let before = parts(&shell);
    over(&mut shell, SECOND);
    shell.settle();
    assert_eq!(parts(&shell), before, "under the pointer");
    press(&mut shell, SECOND, "add");
    shell.settle();
    assert_eq!(words(&mut shell, SECOND), ["Stop watching"]);
    assert_eq!(parts(&shell), before, "added");
    shell.model.dispatch(Command::PopOutStream(SECOND_STREAM));
    shell.pass();
    shell.settle();
    assert_eq!(words(&mut shell, SECOND), ["Bring it back"]);
    assert_eq!(parts(&shell), before, "in its own window");
    press(&mut shell, SECOND, "button");
    press(&mut shell, SECOND, "button");
    shell.settle();
    assert_eq!(words(&mut shell, SECOND), ["Watch", "Add"]);
    assert_eq!(parts(&shell), before, "left");
}

// --- Names ---

#[cfg(feature = "mcp")]
#[test]
fn each_button_is_called_by_what_it_does_with_which_stream() {
    fn called(shell: &mut Harness, id: &str) -> String {
        let element = shell.tree.get_element_by_id_mut(id).expect("the button");
        element.description("a11y_name").expect("a name")
    }
    // Two of others and two of the user's own.
    let state = |watched: usize, apart: usize| {
        let mut state = room(3, 1, 0);
        let shared = &mut state.voice_rooms[0].streams;
        shared.remove(1);
        for source in [StreamSource::Screen, StreamSource::Camera] {
            let mut own = shared[0].clone();
            (own.owner, own.source) = (UserId(1), source);
            shared.push(own);
        }
        let view = state.watching.streams[0].clone();
        let views = shared.iter().take(watched).enumerate();
        state.watching.streams = views
            .map(|(index, stream)| StreamView {
                owner: stream.owner,
                source: stream.source,
                popped_out: index < apart,
                ..view.clone()
            })
            .collect();
        state
    };
    let members = state(1, 0).voice_rooms[0].members.clone();
    let member = |user: u64| {
        let member = members.iter().find(|member| member.user.0 == user);
        member.expect("in the room").name.clone()
    };
    let streams = [
        (FIRST, format!("the screen of {}", member(2))),
        (CAMERA, format!("the camera of {}", member(3))),
        ("strip-stream-1-screen", "your screen".to_owned()),
        ("strip-stream-1-camera", "your camera".to_owned()),
    ];
    let mut watching = Harness::with(state(4, 0));
    let mut apart = Harness::with(state(4, 4));
    // The third stream of a room of its own is on the canvas, and no other.
    let mut beside = Harness::with({
        let mut state = state(1, 0);
        let mut other = state.voice_rooms[0].streams[0].clone();
        other.owner = UserId(4);
        state.voice_rooms[0].streams.push(other);
        state.watching.streams[0].owner = UserId(4);
        state
    });
    for (id, stream) in &streams {
        let button = format!("{id}-button");
        assert_eq!(
            called(&mut watching, &button),
            format!("Stop watching {stream}")
        );
        assert_eq!(called(&mut apart, &button), format!("Bring back {stream}"));
        assert_eq!(called(&mut beside, &button), format!("Watch only {stream}"));
        assert_eq!(
            called(&mut beside, &format!("{id}-add")),
            format!("Add {stream}")
        );
        // Buttons, and no tabs.
        for part in ["", "-button"] {
            let id = format!("{id}{part}");
            let element = watching.tree.get_element_by_id_mut(&id).expect("there");
            assert_eq!(element.description("a11y_role"), None, "{id}");
            assert_eq!(element.description("a11y_selected"), None, "{id}");
        }
    }
    // One that does nothing says why in its name.
    let mut full = Harness::with(room(MAX_WATCHED + 1, MAX_WATCHED, 0));
    let ninth = tile_at(&full, MAX_WATCHED);
    let name = called(&mut full, &format!("{ninth}-add"));
    assert!(
        name.starts_with("Add the ") && name.ends_with(FULL),
        "{name}"
    );
}
