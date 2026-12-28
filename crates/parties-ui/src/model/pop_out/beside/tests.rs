use super::*;

/// 1440 by 900, less 24 on every side.
const AREA: PopOutPlace = place(24, 24, 1392, 852);

const fn place(x: i32, y: i32, width: u32, height: u32) -> PopOutPlace {
    PopOutPlace {
        x,
        y,
        width,
        height,
    }
}

const fn around(area: PopOutPlace, open: &[PopOutPlace]) -> Surroundings<'_> {
    Surroundings {
        area,
        open,
        gap: PopOutPlace::GAP,
        step: PopOutPlace::STEP,
    }
}

fn is_within(place: PopOutPlace, area: PopOutPlace) -> bool {
    let holds = |outer: Span, inner: Span| outer.start <= inner.start && inner.end() <= outer.end();
    holds(area.across(), place.across()) && holds(area.down(), place.down())
}

fn lies_on_one(place: PopOutPlace, open: &[PopOutPlace]) -> bool {
    open.iter().any(|other| !place.is_apart_from(other, 0))
}

/// Numbers that look random and are the same for the same seed (SplitMix64).
struct Dice(u64);

impl Dice {
    /// From `low` to `high`, both among them.
    fn from(&mut self, low: i64, high: i64) -> i64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        low + ((mixed ^ (mixed >> 31)) % (high - low + 1) as u64) as i64
    }

    fn place(&mut self, x: (i64, i64), y: (i64, i64), size: (i64, i64)) -> PopOutPlace {
        place(
            self.from(x.0, x.1) as i32,
            self.from(y.0, y.1) as i32,
            self.from(size.0, size.1) as u32,
            self.from(size.0, size.1) as u32,
        )
    }
}

#[test]
fn alone_or_where_no_other_lies_it_is_where_it_wants_to_be() {
    let wanted = place(936, 606, 480, 270);
    assert_eq!(wanted.beside(around(AREA, &[])), wanted);
    let elsewhere = [place(24, 24, 480, 270)];
    assert_eq!(wanted.beside(around(AREA, &elsewhere)), wanted);
    // The user moved it out of the main window, to another screen.
    let out = place(-1700, 2000, 480, 270);
    assert_eq!(out.beside(around(AREA, &elsewhere)), out);
}

/// Each opens where the last one is: up, then in the next column to the left
/// from the bottom, until there is no room, and then a step from the last.
#[test]
fn eight_open_above_each_other_then_to_the_left_and_then_a_step_apart() {
    let mut open = vec![place(936, 606, 480, 270)];
    while open.len() < 8 {
        let last = open[open.len() - 1];
        open.push(last.beside(around(AREA, &open)));
    }
    let corners: Vec<(i32, i32)> = open.iter().map(|it| (it.x, it.y)).collect();
    assert_eq!(
        corners,
        [
            (936, 606),
            (936, 324),
            (936, 42),
            (444, 606),
            (444, 324),
            (444, 42),
            (476, 74),
            (508, 106),
        ]
    );
    let sizes = open.iter().map(|it| (it.width, it.height));
    assert!(sizes.eq([(480, 270); 8]), "none is made smaller");
}

#[test]
fn a_place_that_another_took_is_left_to_it() {
    let own = place(300, 400, 480, 270);
    let taken = [place(310, 390, 480, 270)];
    let beside = own.beside(around(AREA, &taken));
    assert_eq!(beside, place(300, 390 - 12 - 270, 480, 270));
}

#[test]
fn one_that_is_larger_than_the_area_opens_in_it_in_its_shape() {
    let area = place(0, 0, 900, 700);
    let large = place(0, 0, 1920, 1080);
    let open = [place(0, 0, 200, 100)];
    let beside = large.beside(around(area, &open));
    assert!(is_within(beside, area), "{beside:?}");
    assert!(Proportions::of(1920, 1080).fits(beside.width, beside.height));
}

#[test]
fn a_main_window_without_a_size_puts_it_a_step_from_the_last() {
    let last = place(-32_000, -32_000, 480, 270);
    let beside = last.beside(around(place(0, 0, 0, 0), &[last]));
    assert_eq!(beside, place(-31_968, -31_968, 480, 270));
}

#[test]
fn at_the_edges_of_what_a_number_holds_nothing_overflows() {
    for (x, y) in [(i32::MIN, i32::MIN), (i32::MAX, i32::MAX), (i32::MIN, 0)] {
        let far = place(x, y, u32::MAX, u32::MAX);
        let _ = far.beside(around(far, &[far]));
        let _ = far.beside(around(place(0, 0, 0, 0), &[far, far]));
        let _ = far.inset_by(u32::MAX);
        let small = place(x, y, 480, 270);
        let beside = small.beside(around(place(-1000, -1000, 2000, 2000), &[small]));
        assert!(is_within(beside, place(-1000, -1000, 2000, 2000)));
    }
}

/// Whatever is open and wherever the screen lies: it stays where it wants to be
/// or opens in the area, and lies on another only when every place in the area
/// does.
#[test]
fn it_lies_on_none_while_there_is_room() {
    let (mut searched, mut stepped) = (0, 0);
    for seed in 0..4000 {
        let mut dice = Dice(seed);
        let area = {
            let corner = dice.place((-4000, 4000), (-3000, 3000), (120, 160));
            place(corner.x, corner.y, corner.width, corner.height)
        };
        let (left, top) = (i64::from(area.x), i64::from(area.y));
        let count = dice.from(1, 7);
        let near = ((left - 40, left + 160), (top - 40, top + 160));
        let open: Vec<PopOutPlace> = (0..count)
            .map(|_| dice.place(near.0, near.1, (20, 70)))
            .collect();
        let wanted = dice.place(near.0, near.1, (20, 70));
        let gap = dice.from(0, 12) as u32;
        let around = Surroundings {
            area,
            open: &open,
            gap,
            step: dice.from(1, 40) as u32,
        };
        let beside = wanted.beside(around);
        let what = format!("seed {seed}: {wanted:?} beside {open:?} in {area:?}: {beside:?}");
        assert_eq!(
            (beside.width, beside.height),
            (wanted.width, wanted.height),
            "{what}"
        );
        if !lies_on_one(wanted, &open) {
            assert_eq!(beside, wanted, "{what}");
            continue;
        }
        assert!(is_within(beside, area), "{what}");
        // Every place there is, pixel by pixel.
        let mut everywhere = (0..=area.width - wanted.width)
            .flat_map(|x| (0..=area.height - wanted.height).map(move |y| (x, y)))
            .map(|(x, y)| wanted.at(left + i64::from(x), top + i64::from(y)));
        if lies_on_one(beside, &open) {
            let free = everywhere.find(|place| !lies_on_one(*place, &open));
            assert_eq!(free, None, "{what}");
            stepped += 1;
        } else {
            searched += 1;
        }
    }
    assert!(searched > 500 && stepped > 50, "{searched} and {stepped}");
}

/// The same windows on a screen of another scale have the same places, to the
/// pixel that rounding leaves.
#[test]
fn a_screen_of_another_scale_has_the_same_arrangement() {
    let arranged = |scale: f64| -> Vec<(i32, i32)> {
        let scaled = |place: PopOutPlace| {
            let of = |value: f64| (value * scale).round();
            PopOutPlace {
                x: of(place.x.into()) as i32,
                y: of(place.y.into()) as i32,
                width: of(place.width.into()) as u32,
                height: of(place.height.into()) as u32,
            }
        };
        let mut open = vec![scaled(place(936 - 1600, 606, 480, 270))];
        for _ in 1..6 {
            let around = Surroundings {
                area: scaled(place(24 - 1600, 24, 1392, 852)),
                open: &open,
                gap: (f64::from(PopOutPlace::GAP) * scale).round() as u32,
                step: (f64::from(PopOutPlace::STEP) * scale).round() as u32,
            };
            open.push(open[open.len() - 1].beside(around));
        }
        let logical = |value: i32| (f64::from(value) / scale).round() as i32;
        open.iter()
            .map(|it| (logical(it.x), logical(it.y)))
            .collect()
    };
    let plain = arranged(1.0);
    for scale in [1.25, 1.5, 1.75, 2.0, 3.0] {
        for (one, other) in plain.iter().zip(arranged(scale)) {
            let apart = one.0.abs_diff(other.0).max(one.1.abs_diff(other.1));
            assert!(apart <= 3, "at {scale}: {one:?} and {other:?}");
        }
    }
}
