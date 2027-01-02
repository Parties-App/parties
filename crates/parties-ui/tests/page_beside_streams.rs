//! The page of an activity and the pictures of streams on one canvas, as the window
//! draws them: how wide each is in the windows of the design and in all between, what
//! becomes of the keyboard, and what is drawn of them where there is room for one.
//! What each press does to the two is in `src/live/route/activities/tests`.

mod activity_frame;
mod common;

use activity_frame::{LARGE, SMALL, drawn, focus, taken};
use common::canvas::{Bounds, exactly, opened_in, resize, send};
use common::{Harness, close, on_cell, page::renders, strip::words};
use lurq::{core::NodeId, layout::quad::QuadContent, node::ElementRef};
use parties_ui::{
    Command,
    fixtures::{
        Pictures, activities::POKER, activities::pages::glass_activity_page_beside, glass_canvas,
    },
    model::{ShellState, StreamName, StreamSource, UserId},
};

const FIRST: StreamName = (UserId(2), StreamSource::Screen);
const SECOND: StreamName = (UserId(4), StreamSource::Screen);
const PAGE: &str = "activity-page";
const PICTURES: &str = "stream-canvas";
const STRIP: &str = "stream-strip";
/// Every picture of them.
const WIDE: [(u32, u32); 1] = [(1920, 1080)];

fn state(streams: usize, watched: usize, members: bool) -> ShellState {
    let mut state = glass_activity_page_beside(&Pictures::none(), (streams, watched));
    state.members_panel_open = members;
    state
}

fn opened(state: ShellState, size: (u32, u32)) -> Harness {
    opened_in(false, state, &WIDE, size)
}

/// A key brings the keyboard to the element `id`, and not a press.
fn focus_by_key(shell: &mut Harness, id: &str) {
    focus(shell, id);
    shell.key("Tab");
    shell.keys("Tab", true);
    assert!(shell.ringed(), "{id}");
}

fn holds_both(shell: &Harness) -> bool {
    shell.model.canvas_drawn_signal().get_untracked().holds_both
}

/// Whether the keyboard is on something in the element `id`.
fn has_the_keyboard(shell: &mut Harness, id: &str) -> bool {
    fn holds(element: ElementRef<'_>, node: NodeId) -> bool {
        element.node_id() == node || element.children().into_iter().any(|it| holds(it, node))
    }
    let focused = shell
        .tree
        .focused_element()
        .map(|element| element.node_id());
    let element = shell.tree.get_element_by_id(id);
    element.is_some_and(|element| focused.is_some_and(|focused| holds(element, focused)))
}

/// The page comes in with a movement of its own, and is nowhere else meanwhile.
fn whole(shell: &mut Harness) -> Bounds {
    let (stage, head) = (shell.bounds("room"), shell.bounds("room-header"));
    let top = head.1 + head.3 + 16.0;
    (
        stage.0 + 16.0,
        top,
        stage.2 - 32.0,
        stage.1 + stage.3 - 16.0 - top,
    )
}

/// The page has a column at the right, as high as the canvas, and the pictures the
/// rest; where that is less than they need, what was opened last has all of it.
#[test]
fn a_page_lies_in_a_column_beside_the_pictures() {
    let huge = (2560, 1440);
    for (size, members, canvas, column, watched) in [
        (LARGE, false, 1108.0, Some(400.0), 1..=3),
        (LARGE, true, 832.0, Some(340.0), 1..=3),
        (SMALL, false, 688.0, None, 1..=2),
        (SMALL, true, 412.0, None, 1..=1),
        (huge, false, 2228.0, Some(400.0), 2..=2),
        (huge, true, 1952.0, Some(400.0), 3..=3),
    ] {
        for watched in watched {
            let which = format!("{size:?}, members {members}, {watched}");
            let mut shell = opened(state(3, watched, members), size);
            let all = whole(&mut shell);
            assert!((all.2 - canvas).abs() <= 1.0, "{which}: {all:?}");
            assert_eq!(holds_both(&shell), column.is_some(), "{which}");
            let (page, strip) = (exactly(&mut shell, PAGE), exactly(&mut shell, STRIP));
            assert!((page.1 - all.1).abs() <= 1.0, "{which}: {page:?}");
            assert!(close(page.0 + page.2, all.0 + all.2), "{which}: {page:?}");
            assert!(close(strip.1 - page.1 - page.3, 12.0), "{which}");
            assert!(close(strip.2, all.2), "under both: {which}");
            let Some(column) = column else {
                assert!(close(page.2, all.2), "{which}: {page:?}");
                assert!(!shell.exists(PICTURES), "{which}");
                continue;
            };
            assert!(close(page.2, column), "{which}: {page:?}");
            let pictures = exactly(&mut shell, PICTURES);
            assert!(close(pictures.0, all.0), "{which}: {pictures:?}");
            assert!(close(page.0 - pictures.0 - pictures.2, 8.0), "{which}");
            assert!(close(pictures.3, page.3), "{which}: {pictures:?}");
            assert!(pictures.2 >= 480.0, "{which}: {pictures:?}");
        }
    }
}

/// The plugin is told the place in the column.
#[test]
fn the_page_hears_its_place_beside_the_pictures() {
    let mut shell = opened(state(2, 1, true), LARGE);
    let look = |shell: &Harness| {
        let look = shell.model.page_look_signal().get_untracked();
        look.expect("it is laid out").place.0
    };
    assert!(close(look(&shell), 338.0), "{}", look(&shell));
    send(&mut shell, Command::LeaveStream(FIRST));
    assert!(close(look(&shell), 830.0), "{}", look(&shell));
    send(&mut shell, Command::WatchStream(FIRST.0, FIRST.1));
    assert!(close(look(&shell), 338.0), "{}", look(&shell));
}

/// Around both edges by steps of 3, there and back: the same width is always the same canvas, and it is
/// another one at two places only.
#[test]
fn no_width_of_the_window_is_drawn_in_two_ways() {
    let mut shell = opened(state(3, 2, false), (1260, 900));
    let mut ways = Vec::new();
    for (round, widths) in [
        (1120..1260).step_by(3).collect::<Vec<u32>>(),
        (1120..1260).step_by(3).rev().collect(),
    ]
    .into_iter()
    .enumerate()
    {
        let mut way: Vec<(u32, Option<i32>)> = Vec::new();
        for width in widths {
            resize(&mut shell, (width, 900));
            let page = exactly(&mut shell, PAGE);
            let column = shell.exists(PICTURES).then(|| page.2.round() as i32);
            assert_eq!(holds_both(&shell), column.is_some(), "{width}");
            way.push((width, column));
        }
        let changes = way.windows(2).filter(|pair| pair[0].1 != pair[1].1);
        assert_eq!(changes.count(), 2, "{round}: {way:?}");
        way.sort_unstable();
        ways.push(way);
    }
    assert_eq!(ways[0], ways[1]);
    let of_all: Vec<_> = ways[0].iter().map(|(_, column)| *column).collect();
    assert!(
        [None, Some(340), Some(400)]
            .iter()
            .all(|it| of_all.contains(it))
    );
}

/// Which was opened last is a matter of presses and of no size.
#[test]
fn what_was_opened_last_is_drawn_where_there_is_room_for_one() {
    let mut shell = opened(state(3, 1, true), SMALL);
    let shows = |shell: &mut Harness| (shell.exists(PAGE), shell.exists(PICTURES));
    assert_eq!(shows(&mut shell), (true, false));
    send(&mut shell, Command::AddStream(SECOND));
    assert_eq!(shows(&mut shell), (false, true));
    for size in [LARGE, SMALL, LARGE, SMALL] {
        resize(&mut shell, size);
        let is_small = size == SMALL;
        assert_eq!(shows(&mut shell), (!is_small, true), "{size:?}");
    }
    // The line leads back to it, and the streams are open still.
    shell.click(&format!("activity-{}", POKER.id));
    assert_eq!(shows(&mut shell), (true, false));
    assert_eq!(shell.model.canvas(), [FIRST, SECOND]);
    resize(&mut shell, LARGE);
    assert_eq!(shows(&mut shell), (true, true));
}

/// The strip says of a stream without room that it is watched, and has both presses:
/// to see it and to stop.
#[test]
fn a_stream_without_room_is_in_the_strip_with_both_ways() {
    let tile = |(owner, _): StreamName| format!("strip-stream-{}-screen", owner.0);
    let button = |name| format!("{}-button", tile(name));
    let stop = |name| format!("{}-stop", tile(name));
    let mut shell = opened(state(3, 1, false), SMALL);
    let says = |shell: &mut Harness, name| {
        let (x, y, width, _) = shell.bounds(&tile(name));
        shell.move_to((x + width / 2.0, y + 10.0));
        let mut says = words(shell, &tile(name));
        // That fades where the buttons come.
        says.retain(|word| word != "Watching");
        says
    };
    assert_eq!(says(&mut shell, FIRST), ["Watch", "Stop"]);
    assert_eq!(says(&mut shell, SECOND), ["Watch", "Add"]);
    let add = format!("{}-add", tile(SECOND));
    assert!(shell.exists(&add), "beside one that is watched");
    let watching = format!("{}-watching", tile(FIRST));
    assert!(shell.exists(&watching), "it says so");

    shell.click(&stop(FIRST));
    assert!(shell.model.canvas().is_empty() && shell.exists(PAGE));
    assert!(!shell.exists(&stop(FIRST)) && !shell.exists(&add));

    send(&mut shell, Command::WatchStream(FIRST.0, FIRST.1));
    shell.click(&format!("activity-{}", POKER.id));
    assert!(!shell.exists(PICTURES));
    shell.click(&button(FIRST));
    assert!(shell.exists(PICTURES) && !shell.exists(PAGE));
    assert_eq!(says(&mut shell, FIRST), ["Stop watching"]);
}

/// The way back in the bar of a stream stops that stream, and says so.
#[test]
fn the_way_back_of_a_stream_beside_a_page_stops_it() {
    let mut shell = opened(state(2, 1, false), LARGE);
    shell.over_stream();
    #[cfg(feature = "mcp")]
    {
        let back = shell.name("stream-back");
        let element = shell.tree.get_element_by_id_mut(&back).expect("it");
        let called = element.description("a11y_name");
        assert_eq!(called.as_deref(), Some("Stop watching"));
    }
    shell.click("stream-back");
    assert!(shell.exists(PAGE) && !shell.exists(PICTURES));
    assert!(close(exactly(&mut shell, PAGE).2, 1108.0));
}

/// Who writes on the page writes on while streams come and go beside it.
#[test]
fn the_page_keeps_the_keyboard_beside_a_picture_that_comes() {
    let mut shell = opened(state(3, 0, false), LARGE);
    let acted = drawn(&mut shell);
    shell.click("page:say");
    shell.key("a");
    let writes = shell.focused();
    assert!(writes.is_some() && taken(&acted).len() == 1);
    for command in [
        Command::WatchStream(FIRST.0, FIRST.1),
        Command::AddStream(SECOND),
        Command::LeaveStream(FIRST),
        Command::LeaveStream(SECOND),
    ] {
        send(&mut shell, command.clone());
        assert_eq!(shell.focused(), writes, "{command:?}");
        shell.key("b");
        assert_eq!(taken(&acted).len(), 1, "{command:?}");
    }
}

/// What the keyboard was in goes: it is led to what is drawn in its place.
#[test]
fn the_keyboard_goes_with_what_has_the_room() {
    let mut shell = opened(state(3, 2, false), LARGE);
    focus_by_key(&mut shell, "activity-page-close");
    send(&mut shell, Command::AddStream(SECOND));
    resize(&mut shell, SMALL);
    shell.pass();
    assert!(!shell.exists(PAGE));
    assert!(
        has_the_keyboard(&mut shell, PICTURES),
        "{:?}",
        shell.focused()
    );

    // And the other way round.
    shell.click(&format!("activity-{}", POKER.id));
    resize(&mut shell, LARGE);
    focus_by_key(&mut shell, &on_cell("stream-stop", SECOND));
    resize(&mut shell, SMALL);
    shell.pass();
    assert!(!shell.exists(PICTURES));
    assert!(has_the_keyboard(&mut shell, PAGE), "{:?}", shell.focused());
}

/// The pictures, the page, the strip, as they are seen from the left.
#[test]
fn tab_goes_over_the_pictures_the_page_and_the_strip() {
    let mut shell = opened(state(3, 2, false), LARGE);
    drawn(&mut shell);
    let mut parts: Vec<&str> = Vec::new();
    focus(&mut shell, "room-activities");
    for _ in 0..40 {
        shell.key("Tab");
        let mut all = [PICTURES, PAGE, STRIP].into_iter();
        let part = all.find(|id| has_the_keyboard(&mut shell, id));
        if let Some(part) = part.filter(|part| parts.last() != Some(part)) {
            parts.push(part);
        }
        if parts.len() == 3 {
            break;
        }
    }
    assert_eq!(parts, [PICTURES, PAGE, STRIP]);
}

/// Behind a stream on the whole screen all stays where it was, and the page hears
/// nothing of the size of the monitor.
#[test]
fn the_whole_screen_of_a_stream_moves_nothing_beside_it() {
    let mut shell = opened(state(3, 2, false), LARGE);
    let places = |shell: &mut Harness| {
        let first = exactly(shell, &on_cell("stream-view", FIRST));
        (exactly(shell, PAGE), exactly(shell, PICTURES), first)
    };
    let before = places(&mut shell);
    let heard = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (log, look) = (heard.clone(), shell.model.page_look_signal());
    let _told = lurq::core::effect::Effect::new(move || {
        log.lock().unwrap().push(look.get());
    });
    taken(&heard);
    send(&mut shell, Command::SetStreamFullscreen(Some(FIRST)));
    resize(&mut shell, (2560, 1440));
    send(&mut shell, Command::SetStreamFullscreen(None));
    resize(&mut shell, LARGE);
    assert_eq!(places(&mut shell), before);
    assert_eq!(taken(&heard), []);
}

/// How much room there is for the two is a matter of the window and not of the monitor:
/// the owner of the state is told nothing of a room that is there for a moment.
#[test]
fn the_whole_screen_of_a_stream_makes_no_room_for_the_page() {
    let mut shell = opened(state(3, 1, true), SMALL);
    send(&mut shell, Command::AddStream(SECOND));
    let heard = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (log, drawn) = (heard.clone(), shell.model.canvas_drawn_signal());
    let _told = lurq::core::effect::Effect::new(move || {
        log.lock().unwrap().push(drawn.get().holds_both);
    });
    assert_eq!(taken(&heard), [false]);
    send(&mut shell, Command::SetStreamFullscreen(Some(SECOND)));
    resize(&mut shell, (2560, 1440));
    assert!(!holds_both(&shell));
    send(&mut shell, Command::SetStreamFullscreen(None));
    resize(&mut shell, SMALL);
    assert!(!shell.exists(PAGE) && shell.exists(PICTURES));
    assert!(taken(&heard).iter().all(|holds_both| !holds_both));
}

/// With less motion a page and a picture are there at once, and go at once. Else the
/// pictures come as they do beside another, and what was there is not drawn anew.
#[test]
fn with_less_motion_nothing_moves() {
    // The strip fades with the pointer and by a clock of its own.
    let places = |shell: &mut Harness| {
        let all = whole(shell);
        let under = exactly(shell, STRIP).1;
        let quads = shell.quads().into_iter();
        let inside = quads.filter(|quad| quad.x >= all.0 && quad.y >= all.1 && quad.y < under);
        let places = inside.map(|quad| (quad.x, quad.y, quad.width, quad.height, quad.opacity));
        places.collect::<Vec<_>>()
    };
    let mut shell = opened(state(3, 1, false), LARGE);
    for command in [
        Command::AddStream(SECOND),
        Command::LeaveStream(FIRST),
        Command::LeaveStream(SECOND),
        Command::WatchStream(FIRST.0, FIRST.1),
    ] {
        send(&mut shell, command.clone());
        let at_once = places(&mut shell);
        for _ in 0..3 {
            shell.pass();
        }
        assert!(places(&mut shell) == at_once, "{command:?}");
    }
}

/// A picture that comes beside the page comes in as beside another picture: it is not
/// there at once. The page beside it has its place at once.
#[test]
fn a_picture_comes_in_beside_the_page() {
    let mut shell = opened_in(true, state(3, 1, false), &WIDE, LARGE);
    send(&mut shell, Command::LeaveStream(FIRST));
    shell.settle();
    send(&mut shell, Command::WatchStream(FIRST.0, FIRST.1));
    shell.advance(60);
    assert!(close(exactly(&mut shell, PAGE).2, 400.0));
    let picture = |shell: &mut Harness| {
        let mut quads = shell.quads().into_iter();
        let quad = quads.find(|quad| matches!(quad.content, QuadContent::Video { .. }));
        quad.expect("its picture").transform.a
    };
    let comes = picture(&mut shell);
    assert!(comes > 0.94 && comes < 1.0, "{comes}");
    shell.settle();
    assert_eq!(picture(&mut shell), 1.0);
}

/// What one step of a resize has the window draw anew: beside a page two pictures
/// cost what they cost alone, and the page is laid out once.
#[test]
fn a_page_beside_the_pictures_costs_a_resize_only_itself() {
    let steps = |state: ShellState| {
        let mut shell = opened(state, (1600, 900));
        let profiling = shell.tree.profiling_handle();
        let drawn = renders(&profiling, || {
            for width in (1400..1600).step_by(20) {
                shell.tree.resize(width, 900);
                shell.pass();
            }
        });
        let mut by: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        for render in &drawn {
            *by.entry(render.component).or_default() += 1;
        }
        (drawn.len(), by)
    };
    let mut alone = glass_canvas(&Pictures::none(), 2);
    alone.members_panel_open = false;
    let (without, parts) = steps(alone);
    let (beside, with_page) = steps(state(2, 2, false));
    println!("a resize of ten steps draws {without} parts, and {beside} beside a page");
    for (part, times) in &with_page {
        let alone = parts.get(part).copied().unwrap_or_default();
        // The page is as wide as before, and in the bar of a page are two buttons.
        let of_the_page = if *part == "PageFrame" { 10 } else { 4 };
        assert!(
            *times <= alone + of_the_page,
            "{part}: {times}, {alone} alone"
        );
    }
}
