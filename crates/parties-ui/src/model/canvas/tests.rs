use super::*;

const WIDE: f32 = 16.0 / 9.0;
const ULTRA: f32 = 3440.0 / 1440.0;
const PHONE: f32 = 1080.0 / 2340.0;

/// The canvases of the design: 1020 by 640 with the members open and closed,
/// 1440 by 900 and 1920 by 1080 the same.
const CANVASES: [(f32, f32); 6] = [
    (412.0, 364.0),
    (688.0, 364.0),
    (832.0, 624.0),
    (1108.0, 624.0),
    (1312.0, 804.0),
    (1588.0, 804.0),
];

fn rows(counts: &[usize]) -> Arrangement {
    Arrangement {
        lines: Lines::Rows,
        counts: counts.to_vec(),
    }
}

fn columns(counts: &[usize]) -> Arrangement {
    Arrangement {
        lines: Lines::Columns,
        counts: counts.to_vec(),
    }
}

/// Checks the score of an arrangement against `expected`, which the design
/// gives to a tenth.
fn scores(ratios: &[f32], canvas: (f32, f32), arrangement: &Arrangement, expected: f64) {
    let on = (f64::from(canvas.0), f64::from(canvas.1));
    let cut = Cut::of(arrangement, ratios.len()).expect("of these pictures");
    let score = cut.score(ratios, on).expect("all have a picture");
    // Half a tenth, and what an exact half loses on the way through a ratio
    // of single precision.
    assert!(
        (score - expected).abs() < 0.05 + 1e-4,
        "{arrangement:?} on {canvas:?} scores {score}, not {expected}"
    );
}

fn places(layout: &CanvasLayout) -> Vec<(f32, f32, f32, f32)> {
    let place = |cell: &Cell| (cell.x, cell.y, cell.width, cell.height);
    layout.cells.iter().map(place).collect()
}

fn sizes(layout: &CanvasLayout) -> Vec<(f32, f32)> {
    let size = |cell: &Cell| (cell.width, cell.height);
    layout.cells.iter().map(size).collect()
}

fn laid(ratios: &[f32], canvas: (f32, f32)) -> CanvasLayout {
    arrange(ratios, canvas, None)
}

/// Lays `count` pictures of 16:9 out and checks which arrangement wins, with
/// which score.
fn wide(count: usize, canvas: (f32, f32), wins: &Arrangement, with: f64) -> CanvasLayout {
    let ratios = vec![WIDE; count];
    let layout = laid(&ratios, canvas);
    assert_eq!(
        layout.arrangement.as_ref(),
        Some(wins),
        "{count} on {canvas:?}"
    );
    scores(&ratios, canvas, wins, with);
    layout
}

#[test]
fn the_worked_numbers_of_two_to_four_pictures_hold() {
    const CANVAS: (f32, f32) = (832.0, 624.0);
    let two = wide(2, CANVAS, &rows(&[1, 1]), 308.0);
    assert_eq!(
        places(&two),
        [(142.0, 0.0, 548.0, 308.0), (142.0, 316.0, 548.0, 308.0)]
    );
    scores(&[WIDE; 2], CANVAS, &rows(&[2]), 231.8);

    let three = wide(3, CANVAS, &rows(&[1, 2]), 257.8);
    assert_eq!(
        places(&three),
        [
            (50.0, 0.0, 732.0, 412.0),
            (50.0, 420.0, 362.0, 204.0),
            (420.0, 420.0, 362.0, 204.0),
        ]
    );

    let four = wide(4, CANVAS, &rows(&[2, 2]), 231.8);
    assert_eq!(
        places(&four),
        [
            (0.0, 76.0, 412.0, 232.0),
            (420.0, 76.0, 412.0, 232.0),
            (0.0, 316.0, 412.0, 232.0),
            (420.0, 316.0, 412.0, 232.0),
        ]
    );
    scores(&[WIDE; 4], CANVAS, &rows(&[1, 3]), 200.7);
}

#[test]
fn the_worked_numbers_of_five_to_eight_pictures_hold() {
    const CANVAS: (f32, f32) = (832.0, 624.0);
    let five = wide(5, CANVAS, &columns(&[2, 3]), 217.4);
    let (large, small) = ((497.0, 280.0), (327.0, 184.0));
    assert_eq!(sizes(&five), [large, large, small, small, small]);
    scores(&[WIDE; 5], CANVAS, &rows(&[2, 3]), 180.6);

    let six = wide(6, CANVAS, &rows(&[2, 2, 2]), 202.7);
    assert!(six.cells.iter().all(|cell| cell.width == 360.0));

    let seven = wide(7, CANVAS, &rows(&[2, 2, 3]), 191.3);
    let heights: Vec<f32> = seven.cells.iter().map(|cell| cell.height).collect();
    // 228.6 in the first two rows, by their edges.
    assert_eq!(heights, [229.0, 229.0, 228.0, 228.0, 151.0, 151.0, 151.0]);

    let eight = wide(8, CANVAS, &rows(&[2, 3, 3]), 169.7);
    let mut expected = vec![(0.0, 35.0, 412.0, 232.0), (420.0, 35.0, 412.0, 232.0)];
    for y in [275.0, 436.0] {
        expected.extend([0.0, 280.0, 560.0].map(|x| (x, y, 272.0, 153.0)));
    }
    assert_eq!(places(&eight), expected);
    scores(&[WIDE; 8], CANVAS, &rows(&[2, 2, 4]), 162.3);
}

#[test]
fn the_worked_numbers_of_other_shapes_and_canvases_hold() {
    let mixed = [WIDE, ULTRA, PHONE];
    let layout = laid(&mixed, (832.0, 624.0));
    assert_eq!(layout.arrangement, Some(columns(&[2, 1])));
    scores(&mixed, (832.0, 624.0), &columns(&[2, 1]), 348.1);
    assert_eq!(
        places(&layout),
        [
            (0.0, 31.0, 565.0, 318.0),
            (0.0, 357.0, 565.0, 236.0),
            (573.0, 31.0, 259.0, 562.0),
        ]
    );

    let small = (412.0, 364.0);
    let two = wide(2, small, &rows(&[1, 1]), 178.0);
    assert_eq!(
        places(&two),
        [(48.0, 0.0, 316.0, 178.0), (48.0, 186.0, 316.0, 178.0)]
    );
    let eight = wide(8, small, &rows(&[2, 2, 2, 2]), 85.0);
    assert!(sizes(&eight).iter().all(|size| *size == (151.0, 85.0)));
    let phones = laid(&[PHONE; 8], small);
    assert_eq!(phones.arrangement, Some(rows(&[4, 4])));
    assert!(sizes(&phones).iter().all(|size| *size == (82.0, 178.0)));

    let large = (1312.0, 804.0);
    let two = wide(2, large, &rows(&[1, 1]), 398.0);
    assert!(sizes(&two).iter().all(|size| *size == (708.0, 398.0)));
    let four = wide(4, large, &rows(&[2, 2]), 366.8);
    let corners: Vec<(f32, f32)> = four.cells.iter().map(|cell| (cell.x, cell.y)).collect();
    assert_eq!(
        corners,
        [(0.0, 31.0), (660.0, 31.0), (0.0, 406.0), (660.0, 406.0)]
    );
    let eight = wide(8, large, &rows(&[2, 3, 3]), 248.9);
    let heights: Vec<f32> = eight.cells.iter().map(|cell| cell.height).collect();
    assert_eq!(heights[..2], [339.0; 2]);
    // 224.5, by their edges.
    assert_eq!(heights[2..], [224.0, 224.0, 224.0, 225.0, 225.0, 225.0]);
}

#[test]
fn what_is_shown_stays_until_another_is_a_tenth_better() {
    let two = [WIDE; 2];
    // The members close: one row would be a little better by now.
    let wider = (1108.0, 624.0);
    assert_eq!(laid(&two, wider).arrangement, Some(rows(&[2])));
    scores(&two, wider, &rows(&[2]), 309.4);
    let stayed = arrange(&two, wider, Some(&rows(&[1, 1])));
    assert_eq!(stayed.arrangement, Some(rows(&[1, 1])));

    // Much wider still, it is more than a tenth.
    let much_wider = (1400.0, 624.0);
    let moved = arrange(&two, much_wider, Some(&rows(&[1, 1])));
    assert_eq!(moved.arrangement, Some(rows(&[2])));

    // An arrangement of other pictures is no arrangement of these.
    for other in [rows(&[1, 2]), rows(&[]), rows(&[2, 0])] {
        let anew = arrange(&two, wider, Some(&other));
        assert_eq!(anew.arrangement, Some(rows(&[2])), "{other:?}");
    }
}

#[test]
fn one_picture_has_the_whole_canvas_and_none_has_nothing() {
    let one = laid(&[PHONE], (832.5, 624.25));
    assert_eq!(places(&one), [(0.0, 0.0, 832.5, 624.25)]);
    assert_eq!(one.arrangement, None);
    assert_eq!(laid(&[], (832.0, 624.0)).cells, []);
}

#[test]
fn a_canvas_without_room_draws_nothing_and_breaks_nothing() {
    for canvas in [(0.0, 0.0), (-5.0, 20.0), (12.0, 9.0), (3.0, 900.0)] {
        let layout = laid(&[WIDE; 8], canvas);
        assert_eq!(layout.cells.len(), 8, "{canvas:?}");
        for cell in layout.cells {
            assert!(cell.width >= 0.0 && cell.height >= 0.0, "{canvas:?}");
        }
    }
}

#[test]
fn a_shape_is_kept_within_its_bounds() {
    assert_eq!(picture_ratio(1920, 1080), WIDE);
    assert_eq!(picture_ratio(10_000, 10), 4.0);
    assert_eq!(picture_ratio(10, 10_000), 0.25);
    assert_eq!(picture_ratio(0, 1080), UNKNOWN_RATIO);
    assert_eq!(picture_ratio(1920, 0), UNKNOWN_RATIO);
}

#[test]
fn a_camera_has_room_from_the_cell_of_the_design_on() {
    let cell = |width, height| Cell {
        width,
        height,
        ..Cell::default()
    };
    assert!(cell(480.0, 210.0).holds_camera());
    assert!(!cell(479.0, 400.0).holds_camera());
    assert!(!cell(900.0, 209.0).holds_camera());
}

/// Rows of 2, 3 and 3, as eight screens lie.
#[test]
fn an_arrow_goes_to_the_nearest_on_its_side_and_not_round() {
    let layout = arrange(&[WIDE; 8], (832.0, 624.0), None);
    let next = |from, way| nearest(&layout.cells, from, way);
    let (left, right) = ((-1.0, 0.0), (1.0, 0.0));
    let (up, down) = ((0.0, -1.0), (0.0, 1.0));
    for (from, way, to) in [
        (0, right, Some(1)),
        (0, left, None),
        (1, right, None),
        (0, up, None),
        // Under it lie the first and the half of the second.
        (0, down, Some(2)),
        (1, down, Some(4)),
        (3, down, Some(6)),
        (3, up, Some(0)),
        (4, up, Some(1)),
        (7, up, Some(4)),
        (7, right, None),
        (7, down, None),
        (5, right, Some(6)),
    ] {
        assert_eq!(next(from, way), to, "from {from} by {way:?}");
    }
    assert_eq!(nearest(&layout.cells, 8, right), None);
}

/// Shapes in every mixture the tests below go through: a sequence that only
/// looks like chance, so that a failure comes again.
struct Shapes(u64);

impl Shapes {
    const SOME: [f32; 9] = [
        WIDE,
        ULTRA,
        PHONE,
        4.0 / 3.0,
        1.0,
        9.0 / 16.0,
        32.0 / 9.0,
        0.25,
        4.0,
    ];

    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005) + 1;
        Self::SOME[(self.0 >> 33) as usize % Self::SOME.len()]
    }

    /// Runs `check` over mixtures of two to eight pictures on every canvas.
    fn each(mut check: impl FnMut(&[f32], (f32, f32))) {
        let mut shapes = Self(7);
        for canvas in CANVASES {
            for count in 2..=MAX_WATCHED {
                for shape in Self::SOME {
                    check(&vec![shape; count], canvas);
                }
                for _ in 0..12 {
                    let ratios: Vec<f32> = (0..count).map(|_| shapes.next()).collect();
                    check(&ratios, canvas);
                }
            }
        }
    }
}

#[test]
fn every_picture_is_inside_the_canvas_in_its_shape_and_over_no_other() {
    Shapes::each(|ratios, canvas| {
        let cells = laid(ratios, canvas).cells;
        let said = || format!("{ratios:?} on {canvas:?}: {cells:?}");
        assert_eq!(cells.len(), ratios.len());
        for (index, (cell, ratio)) in cells.iter().zip(ratios).enumerate() {
            assert!(cell.width > 1.0 && cell.height > 1.0, "{}", said());
            assert!(cell.x >= 0.0 && cell.y >= 0.0, "{}", said());
            assert!(cell.x + cell.width <= canvas.0, "{}", said());
            assert!(cell.y + cell.height <= canvas.1, "{}", said());
            // Both edges are rounded, each by half a pixel at the most.
            let off = (cell.width - ratio * cell.height).abs();
            assert!(off <= 1.0 + ratio, "off by {off}: {}", said());
            for other in &cells[..index] {
                let apart = cell.x >= other.x + other.width + CANVAS_GAP
                    || other.x >= cell.x + cell.width + CANVAS_GAP
                    || cell.y >= other.y + other.height + CANVAS_GAP
                    || other.y >= cell.y + cell.height + CANVAS_GAP;
                assert!(apart, "{}", said());
            }
        }
    });
}

#[test]
fn neighbours_are_a_gap_apart_and_the_order_reads_by_lines() {
    Shapes::each(|ratios, canvas| {
        let layout = laid(ratios, canvas);
        let arrangement = layout.arrangement.expect("there is room for all");
        let said = format!("{ratios:?} on {canvas:?}: {arrangement:?}");
        // Along the lines, and across them.
        let along = |cell: &Cell| match arrangement.lines {
            Lines::Rows => (cell.x, cell.x + cell.width),
            Lines::Columns => (cell.y, cell.y + cell.height),
        };
        let across = |cell: &Cell| match arrangement.lines {
            Lines::Rows => (cell.y, cell.y + cell.height),
            Lines::Columns => (cell.x, cell.x + cell.width),
        };
        let mut rest = &layout.cells[..];
        let mut ends = Vec::new();
        for count in &arrangement.counts {
            let (line, after) = rest.split_at(*count);
            for pair in line.windows(2) {
                assert_eq!(along(&pair[1]).0, along(&pair[0]).1 + CANVAS_GAP, "{said}");
                assert_eq!(across(&pair[1]), across(&pair[0]), "{said}");
            }
            if let Some(next) = after.first() {
                assert_eq!(across(next).0, across(&line[0]).1 + CANVAS_GAP, "{said}");
            }
            ends.push((along(&line[0]).0, along(&line[count - 1]).1));
            rest = after;
        }
        // The lines are one block with straight edges.
        assert!(ends.windows(2).all(|pair| pair[0] == pair[1]), "{said}");
    });
}

#[test]
fn the_same_canvas_is_laid_out_the_same() {
    Shapes::each(|ratios, canvas| {
        assert_eq!(laid(ratios, canvas), laid(ratios, canvas));
    });
}

#[test]
fn a_few_pixels_more_or_less_move_no_picture_to_another_line() {
    Shapes::each(|ratios, canvas| {
        let mut shown = laid(ratios, canvas).arrangement;
        let first = shown.clone();
        for step in [3.0, -4.0, 6.0, -2.0, -6.0, 5.0, 0.0] {
            for (right, down) in [(step, 0.0), (0.0, step), (step, step), (step, -step)] {
                let canvas = (canvas.0 + right, canvas.1 + down);
                shown = arrange(ratios, canvas, shown.as_ref()).arrangement;
                assert_eq!(shown, first, "{ratios:?} on {canvas:?}");
            }
        }
    });
}
