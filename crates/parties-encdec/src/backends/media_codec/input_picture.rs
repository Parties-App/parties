//! How a picture is laid out in the buffer of an encoder.

use super::picture_layout::{Chroma, OutputFormat, PictureLayout, Plane, locate};
use crate::convert::i420_len;
use crate::error::DecodeError;
use crate::frame::I420Frame;

/// How much longer than its samples the buffer of a picture may be: for the
/// rows and the ends of rows an encoder asks for beyond the picture. One that
/// asks for more is not believed.
const MOST_PADDING: usize = 4;

/// Where the samples of the pictures of one encoder go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputPicture {
    layout: PictureLayout,
    len: usize,
}

impl InputPicture {
    /// Of an encoder for pictures of `size` that describes its input with
    /// `format`.
    ///
    /// # Errors
    ///
    /// [`DecodeError::UnsupportedFormat`], as [`locate`]: a layout that is not
    /// written here, or numbers that are no picture.
    pub fn of(format: &OutputFormat, size: (u32, u32)) -> Result<Self, DecodeError> {
        let side = |length: u32| i32::try_from(length).ok();
        let format = OutputFormat {
            width: side(size.0),
            height: side(size.1),
            crop: None,
            ..*format
        };
        let most = i420_len(size.0, size.1).saturating_mul(MOST_PADDING);
        let layout = locate(&format, most)?;
        Ok(Self {
            layout,
            len: end_of(&layout),
        })
    }

    /// The bytes one picture takes.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Whether a picture takes no bytes, which none does.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Writes `picture` into `out`, which becomes [`len`](Self::len) bytes
    /// long. A picture smaller than those of the encoder, as one with an odd
    /// side is, goes on with its last column and row.
    pub fn write(&self, picture: &I420Frame, out: &mut Vec<u8>) {
        out.resize(self.len, 0);
        let (width, height) = (self.layout.width as usize, self.layout.height as usize);
        let half = (width.div_ceil(2), height.div_ceil(2));
        let source = |samples, stride: u32| Samples {
            samples,
            stride: stride as usize,
        };
        let y = source(picture.y(), picture.width());
        let u = source(picture.u(), picture.chroma_width());
        let v = source(picture.v(), picture.chroma_width());
        y.write(out, self.layout.luma, 0, 1, (width, height));
        match self.layout.chroma {
            Chroma::Pairs(pairs) => {
                u.write(out, pairs, 0, 2, half);
                v.write(out, pairs, 1, 2, half);
            }
            Chroma::Planes { u: u_out, v: v_out } => {
                u.write(out, u_out, 0, 1, half);
                v.write(out, v_out, 0, 1, half);
            }
        }
    }
}

/// The end of the last row of the last plane.
fn end_of(layout: &PictureLayout) -> usize {
    let (width, height) = (layout.width as usize, layout.height as usize);
    let end = |plane: Plane, rows: usize, row: usize| {
        plane.offset + plane.stride * rows.saturating_sub(1) + row
    };
    let (half_width, half_height) = (width.div_ceil(2), height.div_ceil(2));
    let chroma = match layout.chroma {
        Chroma::Pairs(pairs) => end(pairs, half_height, half_width * 2),
        Chroma::Planes { u, v } => {
            end(u, half_height, half_width).max(end(v, half_height, half_width))
        }
    };
    chroma.max(end(layout.luma, height, width))
}

/// A plane of a picture in memory.
#[derive(Clone, Copy)]
struct Samples<'a> {
    samples: &'a [u8],
    stride: usize,
}

impl Samples<'_> {
    /// Writes `columns` x `rows` samples into `plane` of `out`, each `step`
    /// bytes after the one before, the first of a row `first` bytes in.
    fn write(
        self,
        out: &mut [u8],
        plane: Plane,
        first: usize,
        step: usize,
        (columns, rows): (usize, usize),
    ) {
        let Some(last_row) = (self.samples.len() / self.stride).checked_sub(1) else {
            return;
        };
        for row in 0..rows {
            let from = &self.samples[row.min(last_row) * self.stride..][..self.stride];
            let to = &mut out[plane.offset + row * plane.stride..];
            if step == 1 && columns == self.stride {
                to[..columns].copy_from_slice(from);
                continue;
            }
            let padded = from
                .iter()
                .chain(core::iter::repeat(&from[self.stride - 1]));
            for (to, sample) in to[first..]
                .iter_mut()
                .step_by(step)
                .zip(padded)
                .take(columns)
            {
                *to = *sample;
            }
        }
    }
}
