use super::*;

const WIDE: Proportions = Proportions::WIDE;
/// A main window as the design has it, somewhere.
const LARGE: (u32, u32) = (1440, 900);

const fn place(x: i32, y: i32, (width, height): (u32, u32)) -> PopOutPlace {
    PopOutPlace {
        x,
        y,
        width,
        height,
    }
}

/// A monitor whose taskbar takes `bar` from its bottom.
const fn monitor(x: i32, y: i32, (width, height): (u32, u32), bar: u32, scale: f32) -> Monitor {
    Monitor {
        whole: place(x, y, (width, height)),
        work: place(x, y, (width, height - bar)),
        scale,
        is_primary: false,
    }
}

const fn primary(size: (u32, u32), bar: u32, scale: f32) -> Monitor {
    Monitor {
        is_primary: true,
        ..monitor(0, 0, size, bar, scale)
    }
}

const FULL_HD: Monitor = primary((1920, 1080), 40, 1.0);
const LEFT_ABOVE: Monitor = monitor(-1920, -1080, (1920, 1080), 40, 1.0);
/// What GitHub runs the tests of Windows on.
const RUNNER: Monitor = primary((1024, 768), 40, 1.0);

fn desk(main: PopOutPlace, monitors: &[Monitor]) -> Desk<'_> {
    Desk {
        main,
        scale: monitors.first().map_or(1.0, |monitor| monitor.scale),
        main_is_shown: true,
        monitors,
    }
}

fn opens(desk: &Desk<'_>) -> (i32, i32, u32, f32) {
    let opening = desk.opening(WIDE, None, &[]);
    let PopOutPlace {
        x,
        y,
        width,
        height,
    } = opening.place;
    assert!(WIDE.fits(width, height));
    (x, y, width, opening.scale)
}

fn is_within(place: PopOutPlace, area: PopOutPlace) -> bool {
    place.common_with(area) == Some(place)
}

#[test]
fn a_first_window_opens_in_the_part_of_the_main_window_that_is_on_a_screen() {
    let right = monitor(1920, 0, (2560, 1440), 48, 1.0);
    let sharp = primary((2560, 1440), 72, 1.5);
    let table = [
        (
            "the runner, with most of the main window on its screen",
            place(130, 130, LARGE),
            &[RUNNER][..],
            (1024 - 504, 728 - 294, 480, 1.0),
        ),
        (
            "all of it on a screen",
            place(100, 50, LARGE),
            &[FULL_HD],
            (1540 - 504, 950 - 294, 480, 1.0),
        ),
        (
            "the most of it on the second of two",
            place(1500, 100, LARGE),
            &[FULL_HD, right],
            (2940 - 504, 1000 - 294, 480, 1.0),
        ),
        (
            "on both, over the taskbar of the second",
            place(1010, 900, LARGE),
            &[FULL_HD, right],
            (2450 - 504, 1392 - 294, 480, 1.0),
        ),
        (
            "on one left of and above the primary one",
            place(-1700, -900, LARGE),
            &[FULL_HD, LEFT_ABOVE],
            (-260 - 504, -40 - 294, 480, 1.0),
        ),
        (
            "a part too narrow, at the left edge of all screens",
            place(-3100, -600, LARGE),
            &[FULL_HD, LEFT_ABOVE],
            (-504, -40 - 294, 480, 1.0),
        ),
        (
            "a part too low",
            place(100, 800, LARGE),
            &[FULL_HD],
            (1920 - 504, 1040 - 294, 480, 1.0),
        ),
        (
            "nothing of it but on the taskbar",
            place(100, 1050, LARGE),
            &[FULL_HD],
            (1920 - 504, 1040 - 294, 480, 1.0),
        ),
        (
            "at 150 %",
            place(200, 100, (2160, 1350)),
            &[sharp],
            (2360 - 756, 1368 - 441, 720, 1.5),
        ),
        (
            "at 150 %, with a part that a first window at 100 % had room in",
            place(1900, 900, (2160, 1350)),
            &[sharp],
            (2560 - 756, 1368 - 441, 720, 1.5),
        ),
        (
            "wider and higher than the screen",
            place(-100, -50, LARGE),
            &[primary((1280, 720), 48, 1.0)],
            (1280 - 504, 672 - 294, 480, 1.0),
        ),
        (
            "on no screen",
            place(5000, 5000, LARGE),
            &[LEFT_ABOVE, FULL_HD],
            (1920 - 504, 1040 - 294, 480, 1.0),
        ),
        (
            "no screen is known",
            place(5000, 5000, LARGE),
            &[],
            (6440 - 504, 5900 - 294, 480, 1.0),
        ),
        (
            "none is said to be the primary one",
            place(5000, 5000, LARGE),
            &[LEFT_ABOVE],
            (6440 - 504, 5900 - 294, 480, 1.0),
        ),
    ];
    for (what, main, monitors, expected) in table {
        assert_eq!(opens(&desk(main, monitors)), expected, "{what}");
    }
}

#[test]
fn a_main_window_that_is_hidden_leaves_the_primary_screen() {
    let hidden = Desk {
        main_is_shown: false,
        ..desk(place(-1700, -900, LARGE), &[LEFT_ABOVE, FULL_HD])
    };
    assert_eq!(opens(&hidden), (1920 - 504, 1040 - 294, 480, 1.0));
}

#[test]
fn it_opens_again_where_it_was_if_a_hand_reaches_that() {
    let main = place(100, 50, LARGE);
    let monitors = [FULL_HD, monitor(1920, 0, (3840, 2160), 96, 2.0)];
    let again = |before: PopOutPlace, monitors: &[Monitor]| {
        let opening = desk(main, monitors).opening(WIDE, Some(before), &[]);
        (opening.place, opening.scale)
    };
    let size = (480, 270);
    let new = (place(1036, 656, size), 1.0);
    let table = [
        ("elsewhere", place(1300, 700, size), true),
        ("over an edge", place(-416, 700, size), true),
        ("further over it", place(-417, 700, size), false),
        (
            "behind the taskbar but for a part",
            place(9, 976, size),
            true,
        ),
        ("behind the taskbar", place(9, 977, size), false),
        ("on no screen", place(1066, 1736, size), false),
        ("far off", place(-32_000, -32_000, size), false),
    ];
    for (what, before, is_kept) in table {
        let expected = if is_kept { (before, 1.0) } else { new };
        assert_eq!(again(before, &monitors[..1]), expected, "{what}");
        let unknown = again(before, &[]);
        assert_eq!(unknown, (before, 1.0), "{what}, no screen is known");
    }
    // On the second screen, and once that is gone.
    let second = place(3000, 900, (960, 540));
    assert_eq!(again(second, &monitors), (second, 2.0));
    let (moved, _) = again(second, &monitors[..1]);
    assert_eq!(moved, place(1540 - 984, 950 - 564, (960, 540)));
    // One that is larger than what there is now comes in smaller.
    let (smaller, _) = again(place(3000, 900, (1920, 1080)), &monitors[..1]);
    assert!(is_within(smaller, main) && WIDE.fits(smaller.width, smaller.height));
}

/// Most of the main window is off the screen. The windows of the streams lie as
/// they do inside it otherwise, on whatever screen and at whatever scale.
#[test]
fn they_lie_beside_each_other_on_the_screen() {
    for scale in [1.0_f32, 1.5, 2.0] {
        let units = |logical: i32| (logical as f32 * scale) as i32;
        let size = |width: i32, height: i32| (units(width) as u32, units(height) as u32);
        for (left, top) in [(0, 0), (-1920, 0), (300, -1080)] {
            let (left, top) = (units(left), units(top));
            // The primary one is far from where the main window hangs over.
            let far = Monitor {
                is_primary: true,
                ..monitor(left + units(5000), top, (800, 600), 0, 1.0)
            };
            let screen = monitor(left, top, size(1920, 1080), units(40) as u32, scale);
            let screens = [far, screen];
            let main = place(left + units(1800), top + units(900), size(1440, 900));
            let desk = desk(main, &screens);
            let mut open: Vec<PopOutPlace> = Vec::new();
            for _ in 0..8 {
                let before = open.last().copied();
                let opening = desk.opening(WIDE, before, &open);
                assert_eq!(opening.scale, scale);
                open.push(opening.place);
            }
            let logical = |at: i32, from: i32| ((at - from) as f32 / scale) as i32;
            let corners = open.iter();
            let corners = corners.map(|it| (logical(it.x, left), logical(it.y, top)));
            assert_eq!(
                corners.collect::<Vec<_>>(),
                [
                    (1416, 746),
                    (1416, 464),
                    (1416, 182),
                    (924, 746),
                    (924, 464),
                    (924, 182),
                    (432, 746),
                    (432, 464),
                ],
                "at {scale}, from {left}, {top}"
            );
            assert!(open.iter().all(|it| is_within(*it, screen.work)));
        }
    }
}

/// Wherever the main window is and whatever was before.
#[test]
fn a_hand_reaches_every_window() {
    let screens = [
        RUNNER,
        monitor(-2880, -900, (2880, 1800), 72, 1.5),
        monitor(1024, 300, (1080, 1920), 40, 1.0),
    ];
    let steps = |from: i32| (0..12).map(move |step| from + step * 450);
    for (x, y) in steps(-3600).flat_map(|x| steps(-2000).map(move |y| (x, y))) {
        let desk = desk(place(x, y, LARGE), &screens);
        let mut open: Vec<PopOutPlace> = Vec::new();
        for index in 0..8 {
            // Tall ones and flat ones, and some that were where there is no
            // screen any more.
            let shape = [WIDE, Proportions::of(9, 19), Proportions::of(4, 1)][index % 3];
            let before = (index > 3).then(|| place(y, x, (1600, 900)));
            let opening = desk.opening(shape, before, &open);
            assert!(desk.is_in_reach(opening.place), "{desk:?}: {opening:?}");
            if before.is_none() {
                let mut works = screens.iter().map(|screen| screen.work);
                let is_whole = works.any(|work| is_within(opening.place, work));
                assert!(is_whole, "{desk:?}: {opening:?}");
            }
            open.push(opening.place);
        }
    }
}

/// A Mac with a screen of two pixels to a point, and one of one pixel to its
/// right: the toolkit tells the same pixels of a window on either.
#[test]
fn points_tell_apart_what_pixels_do_not() {
    let told = place(1601, 201, (961, 541));
    assert_eq!(told.divided_by(2.0), place(801, 101, (481, 271)));
    assert_eq!(told.divided_by(1.0), told);
    let left = place(-3200, -400, (960, 540));
    assert_eq!(left.divided_by(2.0), place(-1600, -200, (480, 270)));
}
