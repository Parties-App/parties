//! How the watched streams stand on the canvas: the arithmetic of
//! [`arrange`], without a window, a clock or a text.
//!
//! The order of the streams is cut into consecutive lines in every way there
//! is, once as rows and once as columns, and the cut whose pictures have the
//! largest geometric mean of their heights wins. All lines of a cut are
//! equally long, so the pictures form one block with straight edges, which
//! stands in the middle of the canvas.
//!
//! The rule and its worked numbers are in `docs/design/specs/multi-streams.md`.

use super::watching::MAX_WATCHED;

mod beside;

pub use beside::{CanvasDrawn, OnCanvas, page_column};

/// The room between two pictures, in logical pixels.
pub const CANVAS_GAP: f32 = 8.0;

/// The shape a picture is taken to have until its first one says another.
pub const UNKNOWN_RATIO: f32 = 16.0 / 9.0;

/// How upright and how wide a picture is taken to be at the most, as its
/// width divided by its height. One beyond that is contained in its cell.
pub const RATIOS: (f32, f32) = (0.25, 4.0);

/// The least cell that has the small picture of its owner's camera.
const CAMERA_CELL: (f32, f32) = (480.0, 210.0);

/// A picture with a side of this or less is none: the cut is left out.
const LEAST_SIDE: f64 = 1.0;

/// How much better a later cut has to be than one tried before it.
const TIE: f64 = 1.001;

/// How much better another cut has to be than the one that is shown.
const STAYS: f64 = 1.10;

/// Which way the lines of an arrangement go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    /// From top to bottom.
    Rows,
    /// From left to right.
    Columns,
}

/// The order of the streams, cut into lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrangement {
    pub lines: Lines,
    /// How many pictures each line has.
    pub counts: Vec<usize>,
}

/// The place of one stream on the canvas, in logical pixels from its top
/// left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Cell {
    /// Whether the small picture of the owner's camera has room in it: on
    /// less it would cover more than a third of the width.
    pub fn holds_camera(&self) -> bool {
        self.width >= CAMERA_CELL.0 && self.height >= CAMERA_CELL.1
    }

    /// Its left and its right edge.
    fn across(&self) -> (f32, f32) {
        (self.x, self.x + self.width)
    }

    /// Its upper and its lower edge.
    fn upright(&self) -> (f32, f32) {
        (self.y, self.y + self.height)
    }
}

/// What [`arrange`] makes of the canvas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasLayout {
    /// `None` where nothing is laid out: with one picture, with none, and on
    /// a canvas too small for any.
    pub arrangement: Option<Arrangement>,
    /// A cell for each picture, in their order.
    pub cells: Vec<Cell>,
}

/// The shape of a picture of `width` by `height`, within [`RATIOS`].
pub fn picture_ratio(width: u32, height: u32) -> f32 {
    if width == 0 || height == 0 {
        return UNKNOWN_RATIO;
    }
    (width as f32 / height as f32).clamp(RATIOS.0, RATIOS.1)
}

/// Places pictures with these `ratios` (width divided by height), at most
/// [`MAX_WATCHED`], on a canvas of this size.
///
/// `previous` is the arrangement shown now, as long as the streams are the
/// same: it stays while no other is more than a tenth better, so that a
/// window that is resized scales the pictures and does not move them from
/// line to line.
///
/// One picture is not laid out: its cell is the whole canvas.
pub fn arrange(ratios: &[f32], canvas: (f32, f32), previous: Option<&Arrangement>) -> CanvasLayout {
    debug_assert!(ratios.len() <= MAX_WATCHED);
    let ratios = &ratios[..ratios.len().min(MAX_WATCHED)];
    if ratios.len() < 2 {
        let whole = Cell {
            width: canvas.0,
            height: canvas.1,
            ..Cell::default()
        };
        return CanvasLayout {
            arrangement: None,
            cells: vec![whole; ratios.len()],
        };
    }
    // Whole pixels: no edge is rounded out of the canvas.
    let canvas = (
        f64::from(canvas.0.max(0.0).floor()),
        f64::from(canvas.1.max(0.0).floor()),
    );
    let Some(cut) = best(ratios, canvas, previous) else {
        return CanvasLayout {
            arrangement: None,
            cells: vec![Cell::default(); ratios.len()],
        };
    };
    CanvasLayout {
        arrangement: Some(cut.arrangement(ratios.len())),
        cells: cut.cells(ratios, canvas),
    }
}

/// The picture the arrows go to from the one in `cells[from]`: the nearest to
/// that side, one step `right` or `down` being 1. `None` where there is none:
/// they do not go round.
///
/// The arrow goes straight on if it can: a picture that lies across from this
/// one is nearer than any that does not. Of those with one distance the one
/// whose middle is the least off comes first, then the order.
pub fn nearest(cells: &[Cell], from: usize, (right, down): (f32, f32)) -> Option<usize> {
    let here = cells.get(from)?;
    let sideways = right != 0.0;
    // From edge to edge, as the arrow goes and across it.
    let along = |cell: &Cell| {
        if sideways {
            cell.across()
        } else {
            cell.upright()
        }
    };
    let beside = |cell: &Cell| {
        if sideways {
            cell.upright()
        } else {
            cell.across()
        }
    };
    let ahead = if sideways { right > 0.0 } else { down > 0.0 };
    let (start, side) = (along(here), beside(here));
    let mut best: Option<(usize, [f32; 3])> = None;
    for (index, cell) in cells.iter().enumerate() {
        let (edges, across) = (along(cell), beside(cell));
        let distance = if ahead {
            edges.0 - start.1
        } else {
            start.0 - edges.1
        };
        if index == from || distance < 0.0 {
            continue;
        }
        let apart = (across.0 - side.1).max(side.0 - across.1).max(0.0);
        let off = (across.0 + across.1 - side.0 - side.1).abs();
        let far = [apart, distance, off];
        if best.is_none_or(|(_, least)| far < least) {
            best = Some((index, far));
        }
    }
    best.map(|(index, _)| index)
}

/// The cut that is shown: the best one, unless `previous` is as good as.
fn best(ratios: &[f32], canvas: (f64, f64), previous: Option<&Arrangement>) -> Option<Cut> {
    let mut best: Option<(Cut, f64)> = None;
    for lines in [Lines::Rows, Lines::Columns] {
        // The highest bit is the cut behind the first picture: counting
        // down, the cuts with fewer pictures in the first line come first,
        // then those with fewer in the second.
        for after in (0..1_u32 << (ratios.len() - 1)).rev() {
            let cut = Cut { lines, after };
            let Some(score) = cut.score(ratios, canvas) else {
                continue;
            };
            if best.is_none_or(|(_, before)| score > before * TIE) {
                best = Some((cut, score));
            }
        }
    }
    let (found, score) = best?;
    let shown = previous
        .and_then(|previous| Cut::of(previous, ratios.len()))
        .filter(|shown| {
            shown
                .score(ratios, canvas)
                .is_some_and(|now| score <= now * STAYS)
        });
    Some(shown.unwrap_or(found))
}

/// One way to cut the order into lines.
#[derive(Clone, Copy)]
struct Cut {
    lines: Lines,
    /// A bit for each place between two pictures, the first place the highest:
    /// set where a line ends.
    after: u32,
}

/// One line of a cut.
#[derive(Clone, Copy)]
struct Line {
    /// The first picture of it, and how many it has.
    first: usize,
    count: usize,
    /// The sum of the shapes of its pictures, each its length along the line
    /// divided by its breadth.
    sum: f64,
}

impl Line {
    fn gaps(&self) -> f64 {
        f64::from(CANVAS_GAP) * (self.count - 1) as f64
    }

    /// The breadth of the line that is as long as `length`.
    fn breadth(&self, length: f64) -> f64 {
        (length - self.gaps()) / self.sum
    }
}

impl Cut {
    fn of(arrangement: &Arrangement, pictures: usize) -> Option<Self> {
        let counts = &arrangement.counts;
        if counts.iter().sum::<usize>() != pictures || counts.contains(&0) {
            return None;
        }
        let mut after = 0;
        let mut end = 0;
        for count in &counts[..counts.len() - 1] {
            end += count;
            after |= 1 << (pictures - 1 - end);
        }
        Some(Self {
            lines: arrangement.lines,
            after,
        })
    }

    fn arrangement(&self, pictures: usize) -> Arrangement {
        let mut counts = Vec::new();
        self.each_line(&[1.0; MAX_WATCHED][..pictures], |line| {
            counts.push(line.count);
        });
        Arrangement {
            lines: self.lines,
            counts,
        }
    }

    /// The length of a picture along its line, divided by its breadth.
    fn shape(&self, ratio: f32) -> f64 {
        match self.lines {
            Lines::Rows => f64::from(ratio),
            Lines::Columns => 1.0 / f64::from(ratio),
        }
    }

    fn each_line(&self, ratios: &[f32], mut told: impl FnMut(Line)) {
        let mut line = Line {
            first: 0,
            count: 0,
            sum: 0.0,
        };
        for (index, ratio) in ratios.iter().enumerate() {
            line.count += 1;
            line.sum += self.shape(*ratio);
            let last = index + 1 == ratios.len();
            if last || self.after & (1 << (ratios.len() - 2 - index)) != 0 {
                told(line);
                line = Line {
                    first: index + 1,
                    count: 0,
                    sum: 0.0,
                };
            }
        }
    }

    /// The canvas as the lines see it: along them, and across.
    fn along(&self, canvas: (f64, f64)) -> (f64, f64) {
        match self.lines {
            Lines::Rows => canvas,
            Lines::Columns => (canvas.1, canvas.0),
        }
    }

    /// How long all lines are, and how much they take across with the gaps
    /// between them.
    fn block(&self, ratios: &[f32], canvas: (f64, f64)) -> (f64, f64) {
        let (long, across) = self.along(canvas);
        let (mut lines, mut inverse, mut gaps) = (0.0, 0.0, 0.0);
        self.each_line(ratios, |line| {
            lines += 1.0;
            inverse += 1.0 / line.sum;
            gaps += line.gaps() / line.sum;
        });
        let between = f64::from(CANVAS_GAP) * (lines - 1.0);
        let length = long.min((across - between + gaps) / inverse);
        (length, length * inverse - gaps + between)
    }

    /// The geometric mean of the heights of the pictures; `None` where one
    /// of them would be no picture any more.
    fn score(&self, ratios: &[f32], canvas: (f64, f64)) -> Option<f64> {
        let (length, _) = self.block(ratios, canvas);
        let mut heights = 1.0;
        let mut drawn = true;
        self.each_line(ratios, |line| {
            let breadth = line.breadth(length);
            for ratio in &ratios[line.first..line.first + line.count] {
                let along = breadth * self.shape(*ratio);
                drawn &= breadth > LEAST_SIDE && along > LEAST_SIDE;
                heights *= match self.lines {
                    Lines::Rows => breadth,
                    Lines::Columns => along,
                };
            }
        });
        drawn.then(|| heights.powf(1.0 / ratios.len() as f64))
    }

    fn cells(&self, ratios: &[f32], canvas: (f64, f64)) -> Vec<Cell> {
        let gap = f64::from(CANVAS_GAP);
        let (long, across) = self.along(canvas);
        let (length, breadth) = self.block(ratios, canvas);
        let start = (long - length) / 2.0;
        let mut cells = Vec::with_capacity(ratios.len());
        // The edges are rounded, not the sizes, and what follows a gap
        // begins behind the rounded edge: the gaps stay whole.
        let mut top = (across - breadth) / 2.0;
        let mut from = top.round();
        self.each_line(ratios, |line| {
            let thick = line.breadth(length);
            let to = (top + thick).round();
            let mut left = start;
            let mut begin = left.round();
            for ratio in &ratios[line.first..line.first + line.count] {
                let long = thick * self.shape(*ratio);
                let end = (left + long).round();
                cells.push(self.cell((begin, end), (from, to)));
                left += long + gap;
                begin = end + gap;
            }
            top += thick + gap;
            from = to + gap;
        });
        cells
    }

    fn cell(&self, along: (f64, f64), across: (f64, f64)) -> Cell {
        let (x, y) = match self.lines {
            Lines::Rows => (along, across),
            Lines::Columns => (across, along),
        };
        Cell {
            x: x.0 as f32,
            y: y.0 as f32,
            width: (x.1 - x.0) as f32,
            height: (y.1 - y.0) as f32,
        }
    }
}

#[cfg(test)]
mod tests;
