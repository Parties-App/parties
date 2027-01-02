//! How the canvas lies in the window after a stream had the whole screen, by
//! numbers; what is seen of it is in `tests/stream_canvas_return.rs`.

use super::*;
use crate::{
    components::stream_strip::{GAP, STRIP},
    fixtures::{self, MIXED, Pictures},
    model::MAX_WATCHED,
    theme::metrics::main_panel,
};

type Size = (f32, f32);

const AT_ONCE: Duration = Duration::ZERO;

const MONITOR: Size = (1920.0, 1080.0);

/// What a canvas has in a window without a size, which a minimised one may
/// be told it is.
const NOTHING: Size = (0.0, 0.0);

/// Small, larger, and one maximised on [`MONITOR`].
const WINDOWS: [Size; 7] = [
    (1020.0, 640.0),
    (1020.0, 680.0),
    (1180.0, 720.0),
    (1280.0, 800.0),
    (1440.0, 900.0),
    (1600.0, 900.0),
    (1920.0, 1040.0),
];

/// What the header of the room and the edges of the stage take of the panel
/// the canvas is in, beside the strip.
const AROUND: Size = (32.0, 84.0);

/// The size of the canvas in a window of the size `window`.
fn room_in(window: Size, members: bool) -> Size {
    let panel = main_panel(window, members);
    (panel.0 - AROUND.0, panel.1 - AROUND.1 - STRIP - GAP)
}

/// A canvas, the state it follows, and the time.
struct Canvas {
    laid_out: LaidOut,
    model: ShellModel,
    streams: Vec<StreamName>,
    now: Instant,
}

impl Canvas {
    /// A canvas on which nothing was yet, for `streams` streams of 16:9.
    fn of(streams: usize) -> Self {
        let model = ShellModel::new(fixtures::glass_canvas(&Pictures::none(), streams));
        Self {
            laid_out: LaidOut::default(),
            streams: model.canvas(),
            model,
            now: Instant::now(),
        }
    }

    /// The same as it is after it was laid out in `room`.
    fn laid_out(streams: usize, room: Size) -> Self {
        let mut canvas = Self::of(streams);
        canvas.in_room(room, AT_ONCE);
        canvas
    }

    fn full_screen(&self, on: bool) {
        let mut state = self.model.snapshot();
        state.watching.full_screen = on.then_some(self.streams[0]);
        self.model.apply(state);
        assert_eq!(self.model.full_screen().is_some(), on);
    }

    /// The cells in a window that has `room` for the canvas, `later` than
    /// before.
    fn in_room(&mut self, room: Size, later: Duration) -> Vec<Cell> {
        self.now += later;
        self.laid_out
            .follow(&self.model, &self.streams, room, self.now);
        self.laid_out.layout.cells.clone()
    }

    /// The first stream takes the whole screen, and the window follows.
    fn fill_the_screen(&mut self, members: bool) {
        self.full_screen(true);
        self.in_room(room_in(MONITOR, members), AT_ONCE);
    }

    /// It leaves it, and the window follows to one with `room`.
    fn back_to(&mut self, members: bool, room: Size) -> Vec<Cell> {
        self.full_screen(false);
        self.in_room(room_in(MONITOR, members), AT_ONCE);
        self.in_room(room, AT_ONCE)
    }

    fn keeps_nothing(&self) -> bool {
        self.laid_out.in_window.is_none()
    }
}

/// Every window, with the members panel and without it, for every number of
/// streams that are laid out.
fn each(mut check: impl FnMut(usize, Size, bool)) {
    for members in [true, false] {
        for window in WINDOWS {
            for streams in 2..=MAX_WATCHED {
                check(streams, window, members);
            }
        }
    }
}

#[test]
fn the_canvas_is_as_it_was_in_every_window() {
    // As the design has it, or the table is about other windows.
    assert_eq!(room_in((1440.0, 900.0), false), (1108.0, 624.0));
    each(|streams, window, members| {
        let room = room_in(window, members);
        let mut canvas = Canvas::laid_out(streams, room);
        let before = canvas.in_room(room, AT_ONCE);
        canvas.fill_the_screen(members);
        let which = format!("{streams} at {window:?}, members: {members}");
        assert_eq!(canvas.back_to(members, room), before, "{which}");
        assert!(canvas.keeps_nothing(), "{which}");
    });
}

#[test]
fn a_window_that_comes_back_at_another_size_shows_what_one_shows_that_went_there() {
    each(|streams, window, members| {
        let room = room_in(window, members);
        // The members panel may open or close meanwhile, too.
        let others = WINDOWS.map(|other| [(other, false), (other, true)]);
        for (other, members_then) in others.into_iter().flatten() {
            let to = room_in(other, members_then);
            let expected = Canvas::laid_out(streams, room).in_room(to, AT_ONCE);
            let mut canvas = Canvas::laid_out(streams, room);
            canvas.fill_the_screen(members);
            let found = canvas.back_to(members_then, to);
            assert_eq!(found, expected, "{streams} from {window:?} to {other:?}");
        }
    });
}

#[test]
fn pictures_that_change_their_shape_meanwhile_follow_the_rule() {
    // Drawn once for all: that is what takes time.
    let all = Canvas::of(MAX_WATCHED).model.snapshot();
    let pictures = fixtures::canvas_pictures(&all, &MIXED);
    each(|streams, window, members| {
        let room = room_in(window, members);
        let change = |canvas: &mut Canvas| {
            let theirs = pictures.iter().filter(|picture| {
                let name = (picture.owner, picture.source);
                canvas.streams.contains(&name)
            });
            let theirs: Vec<_> = theirs.cloned().collect();
            assert_eq!(theirs.len(), streams);
            canvas.model.set_stream_surfaces(theirs);
        };
        let mut stayed = Canvas::laid_out(streams, room);
        change(&mut stayed);
        let expected = stayed.in_room(room, AT_ONCE);
        let mut canvas = Canvas::laid_out(streams, room);
        canvas.fill_the_screen(members);
        change(&mut canvas);
        canvas.in_room(room_in(MONITOR, members), AT_ONCE);
        let found = canvas.back_to(members, room);
        assert_eq!(found, expected, "{streams} at {window:?}");
    });
}

#[test]
fn other_streams_than_before_are_laid_out_afresh() {
    each(|streams, window, members| {
        let room = room_in(window, members);
        let which = format!("{streams} at {window:?}, members: {members}");
        for one_more in [true, false] {
            // All but the last are there first, or all are.
            let mut canvas = Canvas::of(streams);
            let last = canvas.streams.pop().expect("a stream");
            let rest = canvas.streams.clone();
            let all = [rest.clone(), vec![last]].concat();
            let (first, then) = if one_more { (rest, all) } else { (all, rest) };
            canvas.streams = first;
            canvas.in_room(room, AT_ONCE);
            canvas.fill_the_screen(members);
            canvas.streams = then;
            canvas.in_room(room_in(MONITOR, members), AT_ONCE);
            let found = canvas.back_to(members, room);
            let expected = arrange(&vec![UNKNOWN_RATIO; found.len()], room, None);
            assert_eq!(found, expected.cells, "{which}, one more: {one_more}");
        }
    });
}

/// Whether two streams stand one over the other.
fn stacked(cells: &[Cell]) -> bool {
    cells[0].x == cells[1].x
}

/// A canvas in a small window without the members panel, where two streams
/// stand one over the other. On the monitor they stand side by side.
fn two() -> (Canvas, Size) {
    let small = room_in((1020.0, 680.0), false);
    let mut canvas = Canvas::laid_out(2, small);
    assert!(stacked(&canvas.in_room(small, AT_ONCE)));
    canvas.fill_the_screen(false);
    canvas.full_screen(false);
    assert!(!stacked(&canvas.in_room(room_in(MONITOR, false), AT_ONCE)));
    (canvas, small)
}

#[test]
fn a_window_that_comes_back_in_steps_or_only_much_later_shows_what_it_did() {
    let (mut canvas, small) = two();
    // Nobody saw what a window is told that is minimised from the whole
    // screen. Here it is told nothing, so that it counts as large as the
    // monitor until it is opened again; `NOTHING` is the other case.
    let step = room_in((1700.0, 1000.0), false);
    canvas.in_room(step, COMES_BACK * 100);
    assert!(stacked(&canvas.in_room(small, COMES_BACK / 2)));
    assert!(canvas.keeps_nothing());
}

#[test]
fn a_window_that_comes_back_larger_soon_forgets_what_it_showed() {
    let (mut canvas, small) = two();
    let larger = room_in((1920.0, 1040.0), false);
    assert!(!stacked(&canvas.in_room(larger, AT_ONCE)));
    // Later the user makes it small: what is on show stays.
    assert!(!stacked(&canvas.in_room(small, COMES_BACK * 2)));
    assert!(canvas.keeps_nothing());
}

#[test]
fn a_canvas_that_came_on_the_whole_screen_is_laid_out_afresh_in_the_window() {
    let small = room_in((1020.0, 680.0), false);
    let mut canvas = Canvas::of(2);
    canvas.fill_the_screen(false);
    assert!(stacked(&canvas.back_to(false, small)));
}

#[test]
fn a_window_minimised_during_the_whole_screen_changes_nothing() {
    let small = room_in((1020.0, 680.0), false);
    let mut canvas = Canvas::laid_out(2, small);
    canvas.fill_the_screen(false);
    let on_screen = canvas.in_room(room_in(MONITOR, false), AT_ONCE);
    assert_eq!(canvas.in_room(NOTHING, COMES_BACK * 100), on_screen);
    assert_eq!(canvas.laid_out.size, Some(small));
    canvas.in_room(room_in(MONITOR, false), AT_ONCE);
    assert!(stacked(&canvas.back_to(false, small)));
}

#[test]
fn a_window_minimised_after_the_whole_screen_shows_what_it_did_however_late() {
    for minimised in [AT_ONCE, COMES_BACK * 100] {
        let (mut canvas, small) = two();
        let large = canvas.in_room(room_in(MONITOR, false), AT_ONCE);
        assert_eq!(canvas.in_room(NOTHING, AT_ONCE), large);
        assert_eq!(canvas.in_room(NOTHING, minimised), large);
        // Opened again it may grow in steps, too.
        canvas.in_room(room_in((1700.0, 1000.0), false), AT_ONCE);
        assert!(stacked(&canvas.in_room(small, COMES_BACK / 2)));
        assert!(canvas.keeps_nothing());
    }
}

#[test]
fn a_window_minimised_without_a_whole_screen_keeps_its_layout() {
    // Side by side there, and that stays in a window where one that comes
    // anew has them one over the other.
    let (large, small) = ((1920.0, 1040.0), (1020.0, 680.0));
    let mut canvas = Canvas::laid_out(2, room_in(large, false));
    let before = canvas.in_room(room_in(large, false), AT_ONCE);
    let expected = canvas.in_room(room_in(small, false), AT_ONCE);
    assert!(!stacked(&expected));
    assert_eq!(canvas.in_room(room_in(large, false), AT_ONCE), before);
    // No size at all, one that only leaves the strip, and one too narrow.
    for none in [NOTHING, (1108.0, 0.0), (0.0, 624.0)] {
        assert_eq!(canvas.in_room(none, AT_ONCE), before, "{none:?}");
        assert!(canvas.keeps_nothing());
    }
    assert_eq!(canvas.in_room(room_in(small, false), AT_ONCE), expected);
}

#[test]
fn a_trip_that_is_over_leaves_nothing_to_the_next_one() {
    let window = (1020.0, 640.0);
    let (with_members, without) = (room_in(window, true), room_in(window, false));
    let mut canvas = Canvas::of(3);
    let third = canvas.streams.pop().expect("a stream");
    canvas.in_room(with_members, AT_ONCE);
    canvas.fill_the_screen(true);
    // The members panel closed meanwhile: another size than before.
    canvas.back_to(false, without);
    assert!(!canvas.keeps_nothing(), "or the test is about nothing");
    canvas.streams.push(third);
    let before = canvas.in_room(without, COMES_BACK / 2);
    // Nothing is laid out for longer than a window takes to come back.
    canvas.now += COMES_BACK * 2;
    canvas.fill_the_screen(false);
    assert_eq!(canvas.back_to(false, without), before);
}

#[test]
fn the_size_of_the_screen_is_the_last_one_the_canvas_had_there() {
    let small = room_in((1020.0, 680.0), false);
    let mut canvas = Canvas::laid_out(2, small);
    // The state is there before the window is.
    canvas.full_screen(true);
    canvas.in_room(small, AT_ONCE);
    canvas.in_room(room_in(MONITOR, false), AT_ONCE);
    canvas.full_screen(false);
    // The window is still as large as the monitor, for as long as it takes.
    canvas.in_room(room_in(MONITOR, false), AT_ONCE);
    canvas.in_room(room_in(MONITOR, false), COMES_BACK * 2);
    assert!(stacked(&canvas.in_room(small, AT_ONCE)));
}

#[test]
fn a_second_trip_begins_while_the_window_is_on_its_way_back() {
    let (mut canvas, small) = two();
    canvas.in_room(room_in((1700.0, 1000.0), false), AT_ONCE);
    canvas.fill_the_screen(false);
    // On the screen for longer than a window takes to come back, and nothing
    // is laid out there.
    canvas.now += COMES_BACK * 2;
    assert!(stacked(&canvas.back_to(false, small)));
}

#[test]
fn as_many_streams_that_are_others_are_laid_out_afresh() {
    // Two that stand side by side keep that in a small window.
    let (large, small) = ((1920.0, 1040.0), (1020.0, 680.0));
    let (large, small) = (room_in(large, false), room_in(small, false));
    let mut canvas = Canvas::of(3);
    let third = canvas.streams.pop().expect("a stream");
    canvas.in_room(large, AT_ONCE);
    assert!(!stacked(&canvas.in_room(small, AT_ONCE)));
    canvas.fill_the_screen(false);
    canvas.streams[1] = third;
    canvas.in_room(room_in(MONITOR, false), AT_ONCE);
    assert!(stacked(&canvas.back_to(false, small)));
}

#[test]
fn shapes_that_change_meanwhile_and_another_size_of_the_window_follow_the_rule() {
    let all = Canvas::of(MAX_WATCHED).model.snapshot();
    let pictures = fixtures::canvas_pictures(&all, &MIXED);
    each(|streams, window, members| {
        let room = room_in(window, members);
        let change = |canvas: &Canvas| {
            let theirs = pictures.iter().take(streams).cloned().collect();
            canvas.model.set_stream_surfaces(theirs);
        };
        for other in WINDOWS {
            let to = room_in(other, members);
            let mut stayed = Canvas::laid_out(streams, room);
            change(&stayed);
            stayed.in_room(room, AT_ONCE);
            let expected = stayed.in_room(to, AT_ONCE);
            let mut canvas = Canvas::laid_out(streams, room);
            canvas.fill_the_screen(members);
            change(&canvas);
            canvas.in_room(room_in(MONITOR, members), AT_ONCE);
            let found = canvas.back_to(members, to);
            assert_eq!(found, expected, "{streams} from {window:?} to {other:?}");
        }
    });
}
