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

/// With a main window of the scale of its monitor.
fn desk(main: PopOutPlace, monitors: &[Monitor]) -> Desk<'_> {
    let desk = Desk {
        main,
        scale: 1.0,
        main_is_shown: true,
        monitors,
    };
    let scale = desk.monitor_of(main).map_or(1.0, |monitor| monitor.scale);
    Desk { scale, ..desk }
}

const fn at(scale: f32, place: PopOutPlace) -> ScaledPlace {
    ScaledPlace { place, scale }
}

/// The size of a window in logical pixels, as the toolkit is asked for it.
fn logical(opening: ScaledPlace) -> (f32, f32) {
    let ScaledPlace { place, scale } = opening;
    (place.width as f32 / scale, place.height as f32 / scale)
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

    // The scale is the one of the primary screen then, not of the main window.
    let sharper = Monitor {
        scale: 2.0,
        ..LEFT_ABOVE
    };
    let monitors = [sharper, FULL_HD];
    let hidden = Desk {
        main_is_shown: false,
        ..desk(place(-1700, -900, LARGE), &monitors)
    };
    assert_eq!(opens(&hidden), (1920 - 504, 1040 - 294, 480, 1.0));
}

#[test]
fn it_opens_again_where_it_was_if_a_hand_reaches_that() {
    let main = place(100, 50, LARGE);
    let monitors = [FULL_HD, monitor(1920, 0, (3840, 2160), 96, 2.0)];
    let again = |before: ScaledPlace, monitors: &[Monitor]| {
        desk(main, monitors).opening(WIDE, Some(before), &[])
    };
    let size = (480, 270);
    let new = at(1.0, place(1036, 656, size));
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
        let before = at(1.0, before);
        let expected = if is_kept { before } else { new };
        assert_eq!(again(before, &monitors[..1]), expected, "{what}");
        let unknown = again(before, &[]);
        assert_eq!(unknown, before, "{what}, no screen is known");
    }
    // On the second screen, where a hand asks for twice the pixels.
    let size = (960, 540);
    let table = [
        ("elsewhere", place(3000, 900, size), true),
        ("over an edge", place(5760 - 128, 900, size), true),
        ("further over it", place(5760 - 127, 900, size), false),
        ("behind the taskbar", place(3000, 2064 - 128, size), true),
        ("further behind it", place(3000, 2064 - 127, size), false),
    ];
    for (what, before, is_kept) in table {
        let before = at(2.0, before);
        let expected = if is_kept { before } else { new };
        assert_eq!(again(before, &monitors), expected, "{what}, at 200 %");
    }
    // One that is larger than what there is now comes in smaller.
    let large = at(2.0, place(3000, 900, (3600, 2025)));
    let ScaledPlace { place, scale } = again(large, &monitors[..1]);
    assert!(is_within(place, main) && WIDE.fits(place.width, place.height));
    assert_eq!((place.width, scale), (1392, 1.0));
}

/// A window that opens on a monitor of another scaling than the one the last
/// was on is as large to the eye, not as many pixels wide.
#[test]
fn it_is_as_large_on_a_monitor_of_another_scaling() {
    let plain = monitor(3840, 0, (1920, 1080), 40, 1.0);
    let sharp = primary((3840, 2160), 96, 2.0);
    let both = [sharp, plain];
    let main_on_sharp = place(200, 100, (2880, 1800));
    let main_on_plain = place(4000, 50, LARGE);
    let on_plain = at(1.0, place(4500, 300, (640, 360)));
    let on_sharp = at(2.0, place(1000, 700, (1280, 720)));
    let table = [
        (
            "from 100 % to 200 %, beside another one",
            (main_on_sharp, &both[..], on_plain, &[on_plain.place][..]),
            2.0,
        ),
        (
            "from 200 % to 100 %, beside another one",
            (main_on_plain, &both, on_sharp, &[on_sharp.place]),
            1.0,
        ),
        (
            "from 100 % to 200 %, its monitor is gone",
            (main_on_sharp, &both[..1], on_plain, &[]),
            2.0,
        ),
        (
            "from 200 % to 100 %, its monitor is gone",
            (main_on_plain, &both[1..], on_sharp, &[]),
            1.0,
        ),
    ];
    for (what, (main, monitors, before, open), scale) in table {
        let opening = desk(main, monitors).opening(WIDE, Some(before), open);
        assert_eq!(opening.scale, scale, "{what}");
        assert_eq!(logical(opening), (640.0, 360.0), "{what}");
        assert!(is_within(opening.place, main), "{what}: {opening:?}");
    }
    // Where it was, it is what it was, whatever the main window is on.
    for (main, before) in [(main_on_sharp, on_plain), (main_on_plain, on_sharp)] {
        assert_eq!(desk(main, &both).opening(WIDE, Some(before), &[]), before);
    }
}

/// Wayland names its monitors, none as the primary one, with whole scales; a
/// window there has 1.5 and is never told where it is.
#[test]
fn it_stays_as_large_where_monitors_have_other_scales_than_windows() {
    let screens = [monitor(0, 0, (2880, 1800), 0, 2.0)];
    // What a window says of itself once it is open.
    let told = |opening: ScaledPlace| {
        let (width, height) = logical(opening);
        let size = ((width * 1.5) as u32, (height * 1.5) as u32);
        at(1.5, place(opening.place.x, opening.place.y, size))
    };
    let large = (2160, 1350);
    for size in [large, (900, 700)] {
        let desk = Desk {
            scale: 1.5,
            ..desk(place(0, 0, size), &screens)
        };
        for is_shown in [true, false] {
            let desk = Desk {
                main_is_shown: is_shown,
                ..desk
            };
            let first = told(desk.opening(WIDE, None, &[]));
            let mut last = first;
            for _ in 0..4 {
                assert_eq!(logical(last), (480.0, 270.0), "{desk:?}");
                last = told(desk.opening(WIDE, Some(last), &[]));
            }
            assert_eq!(last, first);
            let next = desk.opening(WIDE, Some(last), &[last.place]);
            assert_eq!(logical(next), (480.0, 270.0), "{desk:?}, beside another");
        }
    }
    // Nearly as wide as the main window, which has room for it.
    let desk = Desk {
        scale: 1.5,
        ..desk(place(0, 0, large), &screens)
    };
    let wide = at(1.5, place(100, 100, (1920, 1080)));
    let next = desk.opening(WIDE, Some(wide), &[wide.place]);
    assert_eq!(logical(next), (1280.0, 720.0));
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
                let before = open.last().map(|last| at(scale, *last));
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
            let before = (index > 3).then(|| at(1.5, place(y, x, (1600, 900))));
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
