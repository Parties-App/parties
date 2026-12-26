//! Headless tests of the strip under a stream that is watched: which tiles
//! it has and where, what they say, and that nothing moves as one switches
//! between streams. The buttons of a tile are in `stream_strip_buttons.rs`,
//! the keyboard and what moves in `stream_strip_moves.rs`.

mod common;

use common::{Harness, close, strip::*};
use lurq::app::events::MouseButton;
use parties_ui::{
    fixtures::{self, Pictures},
    model::{RoomActivity, ShellState, StreamSource, StreamView, UserId},
};

// --- What stands in the strip ---

#[test]
fn with_two_streams_each_has_a_tile_and_the_people_share_what_they_leave() {
    let mut shell = Harness::with(strip(3, 1));
    assert_eq!(shell.bounds("stream-strip").0, X);
    assert_eq!(tiles(&mut shell), [FIRST, SECOND, CAMERA, "strip-person-1"]);
    let top = shell.bounds("stream-strip").1;
    for (index, id) in [FIRST, SECOND, CAMERA].iter().enumerate() {
        let at = X + index as f32 * STEP;
        assert_eq!(shell.bounds(id), (at, top, STREAM, 116.0), "{id}");
    }
    // At 1440 three streams and a person fit to the pixel.
    let person = shell.bounds("strip-person-1");
    assert_eq!((person.0, person.2), (X + 3.0 * STEP, 178.0));
    assert!(!shell.exists("strip-back") && !shell.exists("strip-more"));
    // The stream above lost nothing to it.
    let stream = shell.bounds("stream-view");
    assert!(close(stream.1 + stream.3 + GAP, top));

    // Two streams and nobody else: they keep their size, at the left.
    change(&mut shell, |state| {
        let room = &mut state.voice_rooms[0];
        room.streams.truncate(2);
        room.members
            .retain(|member| [2, 4].contains(&member.user.0));
    });
    assert_eq!(tiles(&mut shell), [FIRST, SECOND]);
    assert_eq!(shell.bounds(SECOND).0, X + STEP);
    assert_eq!(shell.bounds(SECOND).2, STREAM);
}

/// With one stream there is nothing to switch to: the people alone, and
/// not its owner, whatever music is there beside it.
#[test]
fn with_one_stream_the_strip_has_the_people_without_its_owner() {
    let mut shell = Harness::with(strip(1, 4));
    let people = ["1", "4", "3", "5"].map(|user| format!("strip-person-{user}"));
    assert_eq!(tiles(&mut shell), people);
    assert!(!shell.exists("strip-streams"));
    shares_music(&mut shell, 3);
    assert_eq!(tiles(&mut shell), people);
}

#[test]
fn a_member_with_a_screen_and_a_camera_has_two_tiles_side_by_side() {
    let mut shell = Harness::with(fixtures::glass_stream_camera(&Pictures::none()));
    let seen = tiles(&mut shell);
    assert_eq!(
        seen[..2],
        ["strip-stream-4-screen", "strip-stream-4-camera"]
    );
    assert!(!seen.contains(&"strip-person-4".to_owned()));
    assert_eq!(words(&mut shell, "strip-stream-4-screen"), ["Watching"]);
}

fn shares_music(shell: &mut Harness, user: u64) {
    change(shell, |state| {
        let streams = &mut state.voice_rooms[0].streams;
        let mut music = streams[0].clone();
        (music.owner, music.source) = (UserId(user), StreamSource::Music);
        streams.push(music);
    });
}

/// The texts of the element `id`, joined.
fn said(shell: &Harness, id: &str) -> String {
    let nodes = common::audit::nodes(&shell.tree);
    let texts = (0..nodes.len())
        .filter(|&index| nodes[index].is_text() && common::audit::is_in(&nodes, index, id));
    let texts: Vec<String> = texts
        .filter_map(|index| nodes[index].text.clone())
        .collect();
    texts.join("|")
}

#[test]
fn who_shares_only_music_is_a_person_with_a_sign() {
    let mut shell = Harness::with(strip(2, 2));
    does(&mut shell, 3, RoomActivity::Listening);
    assert!(said(&shell, "strip-person-3").contains("Listening"));
    shares_music(&mut shell, 3);
    assert_eq!(
        tiles(&mut shell),
        [FIRST, SECOND, "strip-person-1", "strip-person-3"]
    );
    let sign = "strip-person-3-music";
    assert_eq!(shell.bounds(sign).2, 14.0);
    assert!(said(&shell, "strip-person-3").contains("Sharing music"));
    // What they do wins over it on the line, and the sign stays.
    for (activity, line) in [
        (RoomActivity::Speaking, "Speaking"),
        (RoomActivity::Muted, "Muted"),
        (RoomActivity::Deafened, "Deafened"),
    ] {
        does(&mut shell, 3, activity);
        let said = said(&shell, "strip-person-3");
        assert!(said.contains(line) && !said.contains("music"), "{said}");
        assert!(shell.exists(sign), "{line}");
    }
    // A name that is too long gives way to the sign.
    change(&mut shell, |state| {
        let members = &mut state.voice_rooms[0].members;
        members.last_mut().expect("a member").name = "Maximiliane Hohenstein".repeat(3);
    });
    let (tile, sign) = (shell.bounds("strip-person-3"), shell.bounds(sign));
    assert!(
        sign.0 + sign.2 <= tile.0 + tile.2 - 16.0,
        "{sign:?} in {tile:?}"
    );
    assert_eq!(sign.2, 14.0);
    // A press on them is a press on a person.
    shell.click("strip-person-3");
    assert_eq!(on_show(&shell), Some((UserId(2), StreamSource::Screen)));
}

// --- What a tile says ---

#[test]
fn chips_and_plate_say_what_the_stream_is_and_who_shares_it() {
    let mut shell = Harness::with(strip(3, 1));
    assert!(said(&shell, SECOND).starts_with("Live"));
    assert!(said(&shell, CAMERA).starts_with("Camera"));
    let (tile, plate) = (
        shell.bounds(CAMERA),
        shell.bounds(&format!("{CAMERA}-plate")),
    );
    assert_eq!((plate.0, plate.1), (tile.0 + 8.0, tile.1 + 82.0));
    assert_eq!(plate.3, 26.0);
    // As wide as what it says, and never wider than the tile lets it.
    assert!(plate.2 < 190.0, "{}", plate.2);
    change(&mut shell, |state| {
        for member in &mut state.voice_rooms[0].members {
            member.name = "Maximiliane Hohenstein".repeat(3);
        }
    });
    let plate = shell.bounds(&format!("{CAMERA}-plate"));
    assert!(close(plate.2, 190.0), "{}", plate.2);
}

/// The signs of what the owner does stand after the name, and stay whole
/// however long the name is. Speech never touches the edge.
#[test]
fn the_plate_has_a_sign_for_what_the_owner_does() {
    let mut shell = Harness::with(strip(2, 1));
    change(&mut shell, |state| {
        state.voice_rooms[0].members[2].name = "Maximiliane Hohenstein".repeat(3);
    });
    let signs = ["speaking", "muted", "deafened"];
    for (activity, sign) in [
        (RoomActivity::Listening, None),
        (RoomActivity::Speaking, Some("speaking")),
        (RoomActivity::Muted, Some("muted")),
        (RoomActivity::Deafened, Some("deafened")),
    ] {
        does(&mut shell, 4, activity);
        let plate = shell.bounds(&format!("{SECOND}-plate"));
        for other in signs {
            let id = format!("{SECOND}-{other}");
            assert_eq!(shell.exists(&id), Some(other) == sign, "{id}");
        }
        let Some(sign) = sign else { continue };
        let bounds = shell.bounds(&format!("{SECOND}-{sign}"));
        assert_eq!(bounds.2, 14.0);
        assert!(
            close(bounds.0 + bounds.2 + 8.0, plate.0 + plate.2),
            "{sign}"
        );
    }
}

/// Another picture that moved would cost and distract: the tiles show the
/// stills, of the stream above too. One that has none is empty.
#[test]
fn every_tile_shows_a_still_and_none_a_live_picture() {
    let shell = Harness::with(strip(3, 1));
    let ids: Vec<String> = common::audit::nodes(&shell.tree)
        .into_iter()
        .filter_map(|node| node.id)
        .collect();
    let stills: Vec<&String> = ids
        .iter()
        .filter(|id| id.starts_with("strip-still-"))
        .collect();
    assert_eq!(stills, ["strip-still-2-screen", "strip-still-4-screen"]);
}

// --- Switching ---

#[test]
fn a_press_puts_a_stream_on_show_and_moves_nothing() {
    let mut shell = Harness::with(strip(4, 1));
    let before = tiles(&mut shell);
    let places: Vec<_> = before.iter().map(|id| shell.bounds(id)).collect();
    press(&mut shell, SECOND, "button");
    assert_eq!(on_show(&shell), Some((UserId(4), StreamSource::Screen)));
    assert_eq!(tiles(&mut shell), before);
    let after: Vec<_> = before.iter().map(|id| shell.bounds(id)).collect();
    assert_eq!(after, places);
    press(&mut shell, CAMERA, "button");
    assert_eq!(on_show(&shell), Some((UserId(3), StreamSource::Camera)));
}

#[test]
fn ones_own_stream_is_there_like_the_others() {
    let mut shell = Harness::with(strip(2, 2));
    change(&mut shell, |state| {
        let mut own = state.voice_rooms[0].streams[0].clone();
        (own.owner, own.source) = (UserId(1), StreamSource::Camera);
        state.voice_rooms[0].streams.insert(0, own);
    });
    let own = "strip-stream-1-camera";
    assert_eq!(tiles(&mut shell)[..3], [own, FIRST, SECOND]);
    assert!(said(&shell, own).ends_with("you"));
    press(&mut shell, own, "button");
    assert_eq!(on_show(&shell), Some((UserId(1), StreamSource::Camera)));
}

#[test]
fn a_stream_in_its_own_window_says_so_and_another_comes_on_the_canvas() {
    let mut state = strip(2, 1);
    state.watching.streams[0].popped_out = true;
    let mut shell = Harness::with(state);
    assert!(shell.exists("stream-popped-out"));
    let own = |id: &str| format!("{id}-own-window");
    assert_eq!(said(&shell, &own(FIRST)), "In its own window");
    assert!(!shell.exists(&format!("{FIRST}-watching")));
    shell.click(SECOND);
    assert_eq!(shell.model.canvas(), [(UserId(4), StreamSource::Screen)]);
    shell.move_to((2.0, 2.0));
    assert!(shell.exists(&format!("{SECOND}-watching")));
    assert!(shell.exists(&own(FIRST)) && !shell.exists(&own(SECOND)));
}

#[test]
fn the_right_button_opens_the_card_of_who_shares() {
    let mut shell = Harness::with(strip(2, 1));
    for (id, user) in [(FIRST, 2), (SECOND, 4), ("strip-person-1", 1)] {
        shell.right_click(id);
        let card = shell.model.snapshot().profile_card.map(|card| card.user);
        assert_eq!(card, Some(UserId(user)), "{id}");
        shell.key("Escape");
    }
    assert_eq!(on_show(&shell), Some((UserId(2), StreamSource::Screen)));
}

#[test]
fn the_middle_button_does_nothing_on_a_tile() {
    let mut shell = Harness::with(strip(2, 1));
    shell.press(SECOND, 0.5, MouseButton::Middle);
    assert_eq!(on_show(&shell), Some((UserId(2), StreamSource::Screen)));
}

#[cfg(feature = "mcp")]
#[test]
fn a_screen_reader_is_told_what_each_tile_is() {
    let mut state = strip(3, 1);
    let mut own = state.voice_rooms[0].streams[0].clone();
    own.owner = UserId(1);
    state.voice_rooms[0].streams.push(own);
    let mut shell = Harness::with(state);
    let members = shell.model.snapshot().voice_rooms[0].members.clone();
    let mut told = |id: &str, what: &str| {
        let element = shell.tree.get_element_by_id_mut(id).expect("the tile");
        element.description(what)
    };
    let name = |user: u64| {
        let member = members.iter().find(|member| member.user.0 == user);
        member.expect("in the room").name.clone()
    };
    let screen = format!("Screen of {}", name(2));
    let camera = format!("Camera of {}", name(3));
    assert_eq!(told(FIRST, "a11y_name"), Some(screen));
    assert_eq!(told(CAMERA, "a11y_name"), Some(camera));
    let own = "strip-stream-1-screen";
    assert_eq!(told(own, "a11y_name").as_deref(), Some("Your screen"));
    // It is no tab of a list any more.
    assert_eq!(told(FIRST, "a11y_role"), None);
}

// --- The arrows and the buttons ---

/// What stands between an arrow and a button at least.
const CLEAR: f32 = 4.0;
/// The buttons of the tiles.
const KINDS: [&str; 4] = ["Watch", "Add", "Stop watching", "Bring it back"];

/// The part of the tile `id` that can be seen, from its left to its right.
fn seen(shell: &mut Harness, id: &str) -> Option<(f32, f32)> {
    let (strip, tile) = (shell.bounds("stream-strip"), shell.bounds(id));
    let (left, right) = (
        tile.0.max(strip.0),
        (tile.0 + tile.2).min(strip.0 + strip.2),
    );
    (right > left).then_some((left, right))
}

/// Brings the pointer to what is seen of the tile `id`, under its buttons.
fn point_at(shell: &mut Harness, id: &str) {
    let (left, right) = seen(shell, id).expect("a tile in view");
    let (_, y, _, height) = shell.bounds(id);
    shell.move_to(((left + right) / 2.0, y + height * 0.9));
}

/// A room with `streams` streams: of three beside each other one is on the
/// canvas, one in a window of its own and one is not watched. `turn` says
/// which is the first.
fn each_third(streams: usize, turn: usize) -> ShellState {
    let mut state = strip(streams, 2);
    let view = state.watching.streams.remove(0);
    let shared = &state.voice_rooms[0].streams;
    for (index, stream) in shared.iter().enumerate() {
        let third = (index + turn) % 3;
        if third < 2 {
            let mut view = view.clone();
            (view.owner, view.source) = (stream.owner, stream.source);
            view.popped_out = third == 1;
            state.watching.streams.push(view);
        }
    }
    state
}

/// The buttons the tile `id` has beside streams on the canvas.
fn buttons_of(shell: &Harness, id: &str) -> Vec<&'static str> {
    let watched = shell.model.snapshot().watching.streams;
    let its =
        |view: &&StreamView| id == format!("strip-stream-{}-{}", view.owner.0, view.source.slug());
    match watched.iter().find(its) {
        None => vec!["Watch", "Add"],
        Some(view) if view.popped_out => vec!["Bring it back"],
        Some(_) => vec!["Stop watching"],
    }
}

/// Whether something stands above or below something else.
fn in_line(one: (f32, f32, f32, f32), other: (f32, f32, f32, f32)) -> bool {
    one.0 < other.0 + other.2 && other.0 < one.0 + one.2
}

/// Looks at every tile an arrow lies over, while its buttons are on show, and
/// counts in `met`, by [`KINDS`], the buttons in line with an arrow.
fn arrows_are_clear(shell: &mut Harness, met: &mut [usize; 4], place: &str) {
    let arrows = ["strip-back", "strip-more"].map(|id| shell.exists(id).then(|| shell.bounds(id)));
    let arrows: Vec<_> = arrows.into_iter().flatten().collect();
    for id in tiles(shell) {
        let tile = shell.bounds(&id);
        let is_under = arrows.iter().any(|arrow| in_line(*arrow, tile));
        if !id.starts_with("strip-stream-") || !is_under {
            continue;
        }
        point_at(shell, &id);
        // What it says at rest may still be fading.
        let mut said = words(shell, &id);
        said.retain(|word| KINDS.contains(&word.as_str()));
        let kinds = buttons_of(shell, &id);
        assert!(
            !whole(shell, &id) || said == kinds,
            "{place}: {id}: {said:?}"
        );
        for (which, word) in ["button", "add"].iter().zip(kinds) {
            let button = shell.bounds(&format!("{id}-{which}"));
            for arrow in arrows.iter().filter(|arrow| in_line(**arrow, button)) {
                let above = button.1 - (arrow.1 + arrow.3);
                let below = arrow.1 - (button.1 + button.3);
                assert!(
                    above.max(below) >= CLEAR,
                    "{place}: {arrow:?} and {word} of {id} {button:?}"
                );
                let kind = KINDS.iter().position(|kind| *kind == word);
                met[kind.expect("a button")] += 1;
            }
        }
    }
}

/// The strip with 3 to 12 streams in a window of `width`, at its start, in its
/// middle and at its end.
fn arrows_are_clear_at(width: u32, members: bool) -> [usize; 4] {
    let mut met = [0; 4];
    for (streams, turn) in (3..=12).flat_map(|streams| [0, 1, 2].map(|turn| (streams, turn))) {
        let mut state = each_third(streams, turn);
        state.members_panel_open = members;
        let mut shell = Harness::with(state);
        shell.tree.resize(width, 900);
        shell.pass();
        shell.pass();
        let hidden = streams as f32 * STEP + 2.0 * 188.0 - shell.bounds("stream-strip").2;
        for (part, by) in [("start", 9e4), ("middle", -hidden / 2.0), ("end", -9e4)] {
            wheel(&mut shell, (by, 0.0));
            let place = format!("{width}, {members}, {streams} streams, {turn}, {part}");
            arrows_are_clear(&mut shell, &mut met, &place);
        }
    }
    met
}

/// Whatever is cut: the arrows are in the corners, the buttons in the middle.
#[test]
fn no_arrow_lies_over_a_button_of_a_tile() {
    let windows = [
        (960, true),
        (1020, true),
        (1440, true),
        (960, false),
        (1020, false),
        (1440, false),
    ];
    let met = std::thread::scope(|scope| {
        let looks = windows
            .map(|(width, members)| scope.spawn(move || arrows_are_clear_at(width, members)));
        looks.map(|look| look.join().expect("the arrows are clear"))
    });
    for (index, kind) in KINDS.iter().enumerate() {
        let times: usize = met.iter().map(|met| met[index]).sum();
        assert!(times > 0, "{kind} was never in line with an arrow");
    }
}

/// What is seen of "Add" on the tile that is cut can be pressed.
#[test]
fn add_on_the_cut_tile_adds_wherever_it_is_pressed() {
    let fourth = {
        let mut shell = Harness::with(strip(8, 2));
        tiles(&mut shell).swap_remove(3)
    };
    for (width, id) in [(1440, fourth.as_str()), (1020, SECOND)] {
        for along in [0.1, 0.5, 0.9] {
            let mut shell = Harness::with(strip(8, 2));
            shell.tree.resize(width, 900);
            shell.pass();
            shell.pass();
            assert!(!whole(&mut shell, id) && shell.exists("strip-more"));
            point_at(&mut shell, id);
            let (_, end) = seen(&mut shell, id).expect("in view");
            let (x, y, wide, height) = shell.bounds(&format!("{id}-add"));
            let at = (x + (end.min(x + wide) - x) * along, y + height / 2.0);
            shell.tree.mouse_move(at.0, at.1);
            shell.tree.mouse_down(at.0, at.1, MouseButton::Left);
            shell.tree.mouse_up(at.0, at.1, MouseButton::Left);
            shell.pass();
            let canvas = shell.model.canvas().into_iter();
            let canvas: Vec<String> = canvas
                .map(|(owner, source)| format!("strip-stream-{}-{}", owner.0, source.slug()))
                .collect();
            assert_eq!(canvas, [FIRST, id], "{width}, {along}");
        }
    }
}
