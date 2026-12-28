//! Headless tests of several streams in windows of their own at once: which
//! window is whose, where each opens, and that what happens to one leaves the
//! others as they are.
//!
//! No window opens (`common::own_window`): each is a tree of its own, opened
//! and closed as the shell and the toolkit do.

mod common;

use common::{
    canvas::{canvas, ended},
    dice::Dice,
    on_cell,
    own_window::{Desk, MAIN, Window},
};
use lurq::core::NodeId;
use parties_proto::limits::MAX_DISPLAY_NAME_CHARS;
use parties_ui::{
    Command,
    fixtures::{self, MIXED, Pictures},
    model::{MAX_WATCHED, PopOutPlace, StreamName, UserId},
};

/// A main window with `streams` streams, those at `apart` in windows of their
/// own.
fn desk(streams: usize, apart: &[usize]) -> (Desk, Vec<StreamName>) {
    let shell = canvas(streams, &MIXED[..1], (MAIN.width, MAIN.height));
    let named = shell.model.canvas();
    let mut desk = Desk::new(shell);
    for index in apart {
        desk.send(Command::PopOutStream(named[*index]));
    }
    (desk, named)
}

fn overlap(one: PopOutPlace, other: PopOutPlace) -> bool {
    let along = |at: i32, size: u32, from: i32, other: u32| {
        i64::from(at) < i64::from(from) + i64::from(other)
            && i64::from(from) < i64::from(at) + i64::from(size)
    };
    along(one.x, one.width, other.x, other.width) && along(one.y, one.height, other.y, other.height)
}

/// What a window is made of, where it is and what it says. What lies over it
/// for half a second, where the window beside it was pressed, is no part of it.
type Look = (Vec<(String, NodeId)>, PopOutPlace, String);

fn look(window: &mut Window) -> Look {
    let nodes = common::audit::nodes(&window.tree).into_iter();
    let named = nodes.filter_map(|node| Some((node.id?, node.node)));
    let its_own = named.filter(|(id, _)| id != "press-shield");
    (its_own.collect(), window.place(), window.title())
}

/// Each window draws the stream it is of and nothing else.
fn each_shows_its_own(desk: &mut Desk, named: &[StreamName]) {
    for window in &mut desk.windows {
        assert_eq!(window.pictures(), 1, "{:?}", window.stream);
        for stream in named {
            let shown = window.exists(&on_cell("stream-live", *stream));
            assert_eq!(shown, *stream == window.stream, "{:?}", window.stream);
        }
    }
}

#[test]
fn each_stream_has_the_window_of_its_name_and_what_happens_to_one_leaves_the_others() {
    // Each of the three goes, in each of the ways there are.
    for (gone, way) in (0..3).flat_map(|gone| (0..4).map(move |way| (gone, way))) {
        let (mut desk, named) = desk(4, &[0, 1, 2]);
        assert_eq!(desk.streams(), named[..3]);
        assert_eq!(desk.shell.model.canvas(), [named[3]]);
        each_shows_its_own(&mut desk, &named);
        let which = format!("{gone} goes, way {way}");
        let stay: Vec<StreamName> = (0..3)
            .filter(|at| *at != gone)
            .map(|at| named[at])
            .collect();
        let before: Vec<Look> = stay.iter().map(|it| look(desk.of(*it))).collect();
        match way {
            0 => desk.of(named[gone]).click_control("pop-out-return"),
            1 => desk.of(named[gone]).click_control("pop-out-close"),
            2 => desk.shell.model.apply(ended(&desk.shell, named[gone])),
            _ => desk.shell.model.dispatch(Command::LeaveStream(named[gone])),
        }
        // They have nothing to draw for it, before anybody passes over them.
        for stream in &stay {
            assert!(!desk.of(*stream).tree.has_active_timeline(), "{which}");
        }
        desk.pass();
        assert_eq!(desk.streams(), stay, "{which}");
        assert_eq!(desk.opened, 3, "{which}: none was opened anew");
        let after: Vec<Look> = stay.iter().map(|it| look(desk.of(*it))).collect();
        assert_eq!(after, before, "{which}");
        each_shows_its_own(&mut desk, &named);
        let on_canvas = if way == 0 {
            vec![named[gone], named[3]]
        } else {
            vec![named[3]]
        };
        assert_eq!(desk.shell.model.canvas(), on_canvas, "{which}");
    }
}

/// The state may go there and back before anything is drawn.
#[test]
fn a_stream_put_out_again_at_once_has_exactly_one_window_where_it_was() {
    let (mut desk, named) = desk(3, &[0, 1]);
    desk.of(named[0]).tree.set_window_position(-900, 40);
    desk.pass();
    let place = desk.of(named[0]).place();
    for round in 1..4 {
        let model = desk.shell.model.clone();
        for _ in 0..round {
            model.dispatch(Command::ReturnStream(named[0]));
            model.dispatch(Command::PopOutStream(named[0]));
        }
        desk.pass();
        assert_eq!(desk.windows.len(), 2);
        assert_eq!(desk.of(named[0]).place(), place);
        assert_eq!(desk.of(named[0]).pictures(), 1);
        // The one it had closed, and one came for all of it.
        assert_eq!(desk.opened, 2 + round);
    }
}

#[test]
fn windows_open_beside_each_other_and_where_they_were() {
    let (mut desk, named) = desk(MAX_WATCHED, &[0, 1, 2, 3, 4, 5]);
    let places: Vec<_> = desk.windows.iter().map(Window::place).collect();
    // The first in the corner, the next above it, 12 between them, and a new
    // column once that is full.
    let first = places[0];
    assert_eq!((first.x, first.y), (936, 606));
    assert_eq!((places[1].x, places[1].y), (936, 606 - 270 - 12));
    assert_eq!((places[2].x, places[2].y), (936, 606 - 2 * 282));
    assert_eq!((places[3].x, places[3].y), (936 - 492, 606));
    for (at, place) in places.iter().enumerate() {
        let mut others = places[..at].iter();
        assert!(!others.any(|other| overlap(*place, *other)), "{places:?}");
    }
    // There is no more room for the next ones: each a step on from the last.
    desk.send(Command::PopOutStream(named[6]));
    desk.send(Command::PopOutStream(named[7]));
    let [last, next] = [6, 7].map(|at| desk.windows[at].place());
    let step = |from: PopOutPlace, to: PopOutPlace| (to.x - from.x, to.y - from.y);
    assert_eq!(step(last, next), (32, 32));

    // Brought back and put out again it is where it was.
    let elsewhere = (-600, 500);
    let tree = &mut desk.of(named[1]).tree;
    tree.set_window_position(elsewhere.0, elsewhere.1);
    desk.pass();
    desk.send(Command::ReturnStream(named[1]));
    desk.send(Command::PopOutStream(named[1]));
    let place = desk.of(named[1]).place();
    assert_eq!((place.x, place.y), elsewhere);
    // But not on a window that is there meanwhile.
    desk.send(Command::ReturnStream(named[1]));
    for stream in [6, 7, 2, 3, 4, 5].map(|at| named[at]) {
        desk.send(Command::ReturnStream(stream));
    }
    let tree = &mut desk.of(named[0]).tree;
    tree.set_window_position(elsewhere.0, elsewhere.1);
    desk.pass();
    desk.send(Command::PopOutStream(named[1]));
    let (one, other) = (desk.of(named[0]).place(), desk.of(named[1]).place());
    assert!(!overlap(one, other), "{one:?} {other:?}");
}

/// The main window is on a screen of 100 %.
#[test]
fn the_next_window_is_as_wide_as_the_last_one_was_on_a_sharper_screen() {
    let (mut desk, named) = desk(2, &[0]);
    // It is dragged there, and the system doubles its pixels.
    let tree = &mut desk.of(named[0]).tree;
    tree.set_scale_factor(2.0);
    tree.resize(1280, 720);
    tree.set_window_position(4000, 300);
    desk.pass();
    // In points on a Mac, and in pixels elsewhere.
    let there = desk.of(named[0]).place().on_the_desk(2.0);
    let kept = desk.shell.model.place_of_own_window(named[0]);
    assert_eq!(kept, Some(there));
    desk.send(Command::PopOutStream(named[1]));
    assert_eq!(desk.of(named[1]).place().width, 640);
}

#[test]
fn no_place_is_kept_of_a_stream_nobody_watches() {
    let (mut desk, named) = desk(3, &[0, 1]);
    let model = desk.shell.model.clone();
    assert!(model.place_of_own_window(named[0]).is_some());
    desk.send(Command::ReturnStream(named[0]));
    assert!(model.place_of_own_window(named[0]).is_some());
    desk.send(Command::LeaveStream(named[0]));
    assert_eq!(model.place_of_own_window(named[0]), None);
    assert!(model.place_of_own_window(named[1]).is_some());
}

/// Whatever ends the room ends all of them at once.
#[test]
fn every_window_closes_with_the_room_and_with_the_party() {
    for lost in [false, true] {
        let (mut desk, _) = desk(4, &[0, 1, 2]);
        assert_eq!(desk.windows.len(), 3);
        if lost {
            let mut state = desk.shell.model.snapshot();
            state.me.room = None;
            state.voice_rooms.clear();
            state.watching.retain(|_| false);
            desk.shell.model.apply(state);
        } else {
            desk.shell.model.dispatch(Command::LeaveRoom);
        }
        for window in &mut desk.windows {
            window.pass();
            assert!(window.closed(), "lost: {lost}");
        }
        desk.pass();
        assert!(desk.windows.is_empty() && desk.opened == 3);
        assert!(desk.shell.model.popped_out().is_empty());
    }
}

#[test]
fn a_window_is_called_as_whose_stream_it_is_and_a_name_can_do_no_harm() {
    let (mut desk, named) = desk(3, &[0, 1, 2]);
    let titles: Vec<String> = desk.windows.iter().map(Window::title).collect();
    let words = |stream: StreamName| {
        let state = desk.shell.model.snapshot();
        let members = &state.voice_rooms[0].members;
        let owner = members.iter().find(|member| member.user == stream.0);
        owner.expect("a member").name.clone()
    };
    for (at, title) in titles.iter().enumerate() {
        assert!(title.contains(&words(named[at])), "{title}");
        assert!(!titles[..at].contains(title), "{titles:?}");
    }

    // A name comes from another member: it is cut, and says nothing the
    // system would do something with.
    let mut state = desk.shell.model.snapshot();
    let hostile = format!("\u{202e}\r\n\0{}", "W".repeat(5000));
    let members = &mut state.voice_rooms[0].members;
    let owner = members.iter_mut().find(|member| member.user == named[0].0);
    owner.expect("a member").name = hostile;
    let blank = members.iter_mut().find(|member| member.user == named[1].0);
    blank.expect("a member").name = "\u{200b}\n".to_owned();
    desk.shell.model.apply(state);
    desk.pass();
    let title = desk.of(named[0]).title();
    let written = |it: &char| *it == 'W';
    assert_eq!(
        title.chars().filter(written).count(),
        MAX_DISPLAY_NAME_CHARS
    );
    assert!(!title.contains(['\u{202e}', '\r', '\n', '\0']), "{title:?}");
    assert!(!desk.of(named[1]).title().trim().is_empty());
    assert_eq!(desk.opened, 3, "a new name is no new window");
}

/// The keys of one are nothing to the others.
#[test]
fn each_window_has_its_own_keyboard() {
    let (mut desk, named) = desk(3, &[0, 1]);
    let key = |window: &mut Window, key: &str| {
        let tree = &mut window.tree;
        tree.key_down(key.to_owned(), key.to_owned(), false, false, false);
        tree.key_up(key.to_owned(), key.to_owned(), false, false, false);
        window.pass();
    };
    key(desk.of(named[1]), "Tab");
    desk.pass();
    assert!(desk.of(named[1]).exists("pop-out-controls"));
    assert!(!desk.of(named[0]).exists("pop-out-controls"));
    // It is on "Bring it back" of that one.
    key(desk.of(named[1]), "Enter");
    desk.pass();
    assert_eq!(desk.streams(), [named[0]]);
    assert_eq!(desk.shell.model.canvas(), [named[1], named[2]]);
}

/// Whatever is done in whatever order, also several things before any of it is
/// drawn: the windows are those of the streams that are to have one.
#[test]
fn there_is_one_window_for_each_stream_that_is_out_whatever_happened() {
    let mut most = 0;
    for seed in 1..=3_u64 {
        let mut dice = Dice::new(seed);
        let (mut desk, named) = desk(5, &[]);
        let whole = fixtures::glass_canvas(&Pictures::none(), 5);
        let mut log = vec![format!("seed {seed}")];
        for _ in 0..40 {
            for _ in 0..=dice.next(3) {
                let stream = named[dice.next(named.len())];
                let command = match dice.next(8) {
                    0..=3 => Command::PopOutStream(stream),
                    4 => Command::ReturnStream(stream),
                    5 => Command::AddStream(stream),
                    6 => Command::LeaveStream(stream),
                    _ => Command::ReturnStreams,
                };
                log.push(format!("{command:?}"));
                desk.shell.model.dispatch(command);
                desk.shell
                    .model
                    .set_stream_surfaces(fixtures::canvas_pictures(&whole, &MIXED[..1]));
            }
            desk.pass();
            let (mut has, mut is_out) = (desk.streams(), desk.shell.model.popped_out());
            has.sort_unstable_by_key(|(owner, _)| owner.0);
            is_out.sort_unstable_by_key(|(owner, _)| owner.0);
            assert_eq!(has, is_out, "{}", log.join("\n"));
            each_shows_its_own(&mut desk, &named);
            most = most.max(has.len());
        }
    }
    assert!(most > 2, "{most} at once");
}

/// What the window is told once another party comes in front: the rooms of that
/// one and who the user is there, and apart from these the room the voice stays
/// in (`live::project`). `user` is who has the number of the user there.
fn another_party_comes_in_front(desk: &mut Desk, user: UserId) {
    let mut state = desk.shell.model.snapshot();
    let own = state.me.room.as_mut().expect("the user is in a room");
    own.party = Some("Cinema Sunday".to_owned());
    let own = own.id;
    let rooms = std::mem::take(&mut state.voice_rooms);
    state.voice_elsewhere = rooms.into_iter().find(|room| room.id == own);
    state.me.user = user;
    state.watching.retain(|view| view.popped_out);
    desk.shell.model.apply(state);
    desk.pass();
}

/// The client writes what changed on a thread of its own, one signal after the
/// other, and a window may be drawn after any of them.
#[test]
fn no_window_is_empty_while_another_party_comes_in_front() {
    let (mut desk, named) = desk(3, &[0, 1]);
    let here = desk.shell.model.snapshot();
    another_party_comes_in_front(&mut desk, named[0].0);
    let elsewhere = desk.shell.model.snapshot();
    let model = desk.shell.model.clone();
    let mut drawn = 0;
    std::thread::scope(|scope| {
        let turns = scope.spawn(move || {
            for _ in 0..400 {
                model.apply(here.clone());
                model.apply(elsewhere.clone());
            }
        });
        while !turns.is_finished() {
            for window in &mut desk.windows {
                window.pass();
                assert_eq!(window.pictures(), 1, "{:?}", window.stream);
            }
            drawn += 1;
        }
    });
    assert!(drawn > 1, "the windows were drawn meanwhile");
}

#[test]
fn the_windows_go_on_with_another_party_in_front() {
    let (mut desk, named) = desk(3, &[0, 1]);
    let apart = [named[0], named[1]];
    let titles = |desk: &mut Desk| apart.map(|stream| desk.of(stream).title());
    let before = titles(&mut desk);
    assert_ne!(before[0], before[1]);
    another_party_comes_in_front(&mut desk, named[0].0);
    assert_eq!(desk.streams(), apart);
    assert_eq!(titles(&mut desk), before, "whose stream it is");
    each_shows_its_own(&mut desk, &named);
    for stream in apart {
        let window = desk.of(stream);
        assert!(!window.exists("pop-out-controls"));
        window
            .tree
            .key_down("Tab".into(), "Tab".into(), false, false, false);
        window.pass();
        assert!(window.exists("pop-out-controls"), "by the keyboard");
        window.hover();
        assert!(window.exists("pop-out-controls"), "by the pointer");
    }
    // The picture is what a window is moved by, and its edges size it.
    let place = desk.of(named[0]).place();
    assert_eq!(
        desk.shell.model.place_of_own_window(named[0]),
        Some(place),
        "where it is, is kept"
    );
    desk.of(named[1]).click_control("pop-out-close");
    desk.pass();
    assert_eq!(desk.streams(), [named[0]]);
    each_shows_its_own(&mut desk, &named);
}
