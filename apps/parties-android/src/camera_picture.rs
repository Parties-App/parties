//! From the memory of a camera of Android (`YUV_420_888`) to an upright
//! picture. The three planes may lie apart, or U and V in turns; the rows may
//! be longer than the picture. Nothing here calls the system, so it is tested
//! without a phone.

use parties_encdec::{FrameError, GpuFrame, I420Frame};
use parties_video::CapturedFrame;

/// `picture` as captured at `capture_us`. The codecs count time in units of
/// 100 ns, and the viewers show it by that time.
pub fn captured(picture: I420Frame, capture_us: i64) -> CapturedFrame {
    CapturedFrame {
        frame: GpuFrame::from_i420(picture, capture_us.saturating_mul(10)),
        capture_us,
    }
}

/// How the memory of a picture is laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    /// How many bytes the rows of Y are apart.
    pub luma_row: usize,
    /// How many bytes the rows of U and of V are apart.
    pub chroma_row: usize,
    /// How many bytes two values in a row of U and of V are apart.
    pub chroma_step: usize,
}

/// Turns pictures. It keeps its memory from one to the next.
#[derive(Default)]
pub struct Upright {
    planes: [Vec<u8>; 3],
}

impl Upright {
    /// The picture in the planes Y, U and V, turned clockwise by `quarters`.
    ///
    /// # Errors
    ///
    /// The planes do not hold what the layout says, or the picture is too
    /// large.
    pub fn picture(
        &mut self,
        layout: &Layout,
        planes: [&[u8]; 3],
        quarters: u8,
    ) -> Result<I420Frame, FrameError> {
        let (width, height) = (layout.width as usize, layout.height as usize);
        let chroma = (width.div_ceil(2), height.div_ceil(2));
        let laid_out = [
            ("Y", (width, height), layout.luma_row, 1),
            ("U", chroma, layout.chroma_row, layout.chroma_step),
            ("V", chroma, layout.chroma_row, layout.chroma_step),
        ];
        for (index, (plane, size, row, step)) in laid_out.into_iter().enumerate() {
            turn(
                &mut self.planes[index],
                planes[index],
                size,
                (row, step),
                quarters,
            )
            .ok_or(FrameError::PlaneTooShort { plane })?;
        }
        let [y, u, v] = &self.planes;
        let (width, height) = if quarters.is_multiple_of(2) {
            (layout.width, layout.height)
        } else {
            (layout.height, layout.width)
        };
        let chroma_row = width.div_ceil(2) as usize;
        I420Frame::from_planes(width, height, y, width as usize, u, v, chroma_row)
    }
}

/// Writes a plane of `size` whose values are `row` and `step` bytes apart
/// turned and close together. `None` when `from` does not hold it.
fn turn(
    to: &mut Vec<u8>,
    from: &[u8],
    (width, height): (usize, usize),
    (row, step): (usize, usize),
    quarters: u8,
) -> Option<()> {
    let last_row = height.checked_sub(1)?.checked_mul(row)?;
    let last_step = width.checked_sub(1)?.checked_mul(step)?;
    if last_row.checked_add(last_step)? >= from.len() {
        return None;
    }
    // Where the first value comes from, and how far it is from there to the
    // next in a row and to the next row, forwards or backwards.
    let (forwards, down) = (step.cast_signed(), row.cast_signed());
    let (first, next, next_row) = match quarters % 4 {
        0 => (0, forwards, down),
        1 => (last_row, -down, forwards),
        2 => (last_row + last_step, -forwards, -down),
        _ => (last_step, down, -forwards),
    };
    let (columns, rows) = if quarters.is_multiple_of(2) {
        (width, height)
    } else {
        (height, width)
    };
    to.clear();
    to.reserve(columns * rows);
    let mut start = first;
    for _ in 0..rows {
        if next == 1 {
            to.extend_from_slice(&from[start..start + columns]);
        } else {
            let mut at = start;
            to.extend((0..columns).map(|_| {
                let value = from[at];
                at = at.wrapping_add_signed(next);
                value
            }));
        }
        start = start.wrapping_add_signed(next_row);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plane of these rows with `gap` bytes of rubbish after each value and
    /// `rest` after each row but the last, as the system hands them over.
    fn plane(rows: &[&[u8]], gap: usize, rest: usize) -> (Vec<u8>, usize) {
        let mut bytes = Vec::new();
        for row in rows {
            for value in *row {
                bytes.push(*value);
                bytes.extend(std::iter::repeat_n(0xEE, gap));
            }
            bytes.extend(std::iter::repeat_n(0xEE, rest));
        }
        bytes.truncate(bytes.len() - gap - rest);
        (bytes, rows[0].len() * (gap + 1) + rest)
    }

    /// 4 x 2, in the memory of a camera whose U and V lie in turns.
    fn picture(quarters: u8) -> I420Frame {
        let (y, luma_row) = plane(&[&[1, 2, 3, 4], &[5, 6, 7, 8]], 0, 3);
        let (u, chroma_row) = plane(&[&[10, 11]], 1, 2);
        let (v, _) = plane(&[&[20, 21]], 1, 2);
        let layout = Layout {
            width: 4,
            height: 2,
            luma_row,
            chroma_row,
            chroma_step: 2,
        };
        Upright::default()
            .picture(&layout, [&y, &u, &v], quarters)
            .expect("a picture")
    }

    #[test]
    fn a_picture_is_turned_clockwise_with_its_colours() {
        type Turned = ((u32, u32), [u8; 8], [u8; 2], [u8; 2]);
        let expected: [Turned; 4] = [
            ((4, 2), [1, 2, 3, 4, 5, 6, 7, 8], [10, 11], [20, 21]),
            ((2, 4), [5, 1, 6, 2, 7, 3, 8, 4], [10, 11], [20, 21]),
            ((4, 2), [8, 7, 6, 5, 4, 3, 2, 1], [11, 10], [21, 20]),
            ((2, 4), [4, 8, 3, 7, 2, 6, 1, 5], [11, 10], [21, 20]),
        ];
        for (quarters, (size, y, u, v)) in (0..).zip(expected) {
            let turned = picture(quarters);
            assert_eq!((turned.width(), turned.height()), size);
            assert_eq!(turned.y(), y, "{quarters} quarters");
            assert_eq!((turned.u(), turned.v()), (&u[..], &v[..]));
        }
    }

    #[test]
    fn a_picture_has_its_time_in_the_units_of_the_codecs() {
        let gray = I420Frame::from_planes(2, 2, &[16; 4], 2, &[128], &[128], 1);
        let frame = captured(gray.expect("a picture"), 1_234_567);
        assert_eq!(frame.capture_us, 1_234_567);
        assert_eq!(frame.frame.timestamp, 12_345_670);
    }

    #[test]
    fn planes_that_lie_apart_are_read_too() {
        let (y, _) = plane(&[&[1, 2], &[3, 4], &[5, 6], &[7, 8]], 0, 0);
        let layout = Layout {
            width: 2,
            height: 4,
            luma_row: 2,
            chroma_row: 5,
            chroma_step: 1,
        };
        let chroma = [30, 0, 0, 0, 0, 31];
        let turned = Upright::default()
            .picture(&layout, [&y, &chroma, &chroma], 1)
            .expect("a picture");
        assert_eq!(turned.y(), [7, 5, 3, 1, 8, 6, 4, 2]);
        assert_eq!(turned.u(), [31, 30]);
    }

    /// A phone that says something else than it hands over ends in an error,
    /// whatever the numbers are.
    #[test]
    fn a_plane_that_is_too_short_is_an_error() {
        let bytes = [0_u8; 16];
        let layout = Layout {
            width: 4,
            height: 4,
            luma_row: 4,
            chroma_row: 4,
            chroma_step: 2,
        };
        let mut upright = Upright::default();
        let whole = [&bytes[..], &bytes[..7], &bytes[..7]];
        assert!(upright.picture(&layout, whole, 1).is_ok());
        for (index, plane) in ["Y", "U", "V"].into_iter().enumerate() {
            let mut cut = whole;
            cut[index] = &cut[index][1..];
            let refused = upright.picture(&layout, cut, 1);
            assert_eq!(refused, Err(FrameError::PlaneTooShort { plane }));
        }
        for luma_row in [5, usize::MAX, usize::MAX / 2] {
            let odd = Layout { luma_row, ..layout };
            assert!(upright.picture(&odd, whole, 3).is_err());
        }
        let nothing = Layout { width: 0, ..layout };
        assert!(upright.picture(&nothing, whole, 0).is_err());
    }
}
