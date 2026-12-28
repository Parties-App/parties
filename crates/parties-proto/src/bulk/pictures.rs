//! Profile pictures as the parts of a page
//! (`docs/architecture/03-protocol-v2.md` section 7).

use bytes::{Bytes, BytesMut};
use thiserror::Error;

use crate::limits::{MAX_PICTURE_LEN, MAX_PICTURES_PER_FETCH, PICTURE_PART_LEN};
use crate::v2::{FetchPicture, PictureFormat, PicturePage, PicturePart};

/// Cuts one picture into the parts `FetchPicture` returns for it: every
/// part but the last carries [`PICTURE_PART_LEN`] bytes. The parts are
/// slices of `data`, not copies.
///
/// `index` is the place of the picture's hash in the request. A picture
/// longer than [`MAX_PICTURE_LEN`] gives no parts: the server never stores
/// one.
#[must_use]
pub fn picture_parts(index: u32, format: PictureFormat, data: &Bytes) -> Vec<PicturePart> {
    let Ok(size) = u32::try_from(data.len()) else {
        return Vec::new();
    };
    if data.is_empty() || data.len() > MAX_PICTURE_LEN {
        return Vec::new();
    }
    (0..data.len())
        .step_by(PICTURE_PART_LEN)
        .map(|start| {
            let end = data.len().min(start + PICTURE_PART_LEN);
            let first = start == 0;
            PicturePart {
                index,
                format: if first { format.into() } else { 0 },
                size: if first { size } else { 0 },
                data: data.slice(start..end),
                missing: false,
            }
        })
        .collect()
}

/// The part that says the server holds no picture with the hash at `index`
/// of the request.
#[must_use]
pub fn missing_picture(index: u32) -> PicturePart {
    PicturePart {
        index,
        missing: true,
        ..PicturePart::default()
    }
}

/// Why the parts of a `FetchPicture` result are not the pictures asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum PictureError {
    /// A part names a picture the request did not ask for, or the parts
    /// are not in the order of the request.
    #[error("part {part} is out of order or names no picture of the request")]
    OutOfOrder {
        /// The place of the part in the page.
        part: usize,
    },
    /// The first part of a picture announces no size, or one above
    /// [`MAX_PICTURE_LEN`].
    #[error("picture {index} announces {size} bytes; a picture has 1 to 131072")]
    BadSize {
        /// The place of the picture in the request.
        index: usize,
        /// The size announced.
        size: u32,
    },
    /// The first part of a picture names no format this version knows.
    #[error("picture {index} has the unknown format {format}")]
    UnknownFormat {
        /// The place of the picture in the request.
        index: usize,
        /// The number of the format.
        format: i32,
    },
    /// A part is not of the length the chunking rule gives it: every part
    /// but the last of a picture carries [`PICTURE_PART_LEN`] bytes, and
    /// the parts together carry the size announced.
    #[error("picture {index} has a part of the wrong length")]
    BadPart {
        /// The place of the picture in the request.
        index: usize,
    },
    /// The page ends before every picture of the request is complete.
    #[error("the page ends before picture {index} is complete")]
    Incomplete {
        /// The place of the first picture that is not complete.
        index: usize,
    },
}

/// One picture of a `FetchPicture` result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchedPicture {
    /// The file format.
    pub format: PictureFormat,
    /// The bytes of the picture. The caller checks them against the hash
    /// it asked for before it uses them.
    pub data: Bytes,
}

/// Joins the parts of a `FetchPicture` result into pictures: one entry for
/// every hash of the request, in its order, `None` where the server holds
/// no such picture.
///
/// A picture that came in one part is a slice of the frame that carried
/// it; a longer one is copied once into a buffer of its announced size.
///
/// # Errors
///
/// A [`PictureError`] when the parts break the rules of
/// [`PicturePart`]: the result is then not to be used.
pub fn pictures(
    request: &FetchPicture,
    page: PicturePage,
) -> Result<Vec<Option<FetchedPicture>>, PictureError> {
    /// A picture whose parts are still arriving.
    struct Open {
        format: PictureFormat,
        size: usize,
        data: BytesMut,
    }

    let wanted = request.sha512.len();
    let mut done: Vec<Option<FetchedPicture>> =
        Vec::with_capacity(wanted.min(MAX_PICTURES_PER_FETCH));
    let mut open: Option<Open> = None;

    for (place, part) in page.parts.into_iter().enumerate() {
        let index = done.len();
        let names_current = usize::try_from(part.index).is_ok_and(|named| named == index);
        if !names_current || index >= wanted {
            return Err(PictureError::OutOfOrder { part: place });
        }
        let Some(picture) = &mut open else {
            // The first part of the picture at `index`.
            if part.missing {
                if !part.data.is_empty() {
                    return Err(PictureError::BadPart { index });
                }
                done.push(None);
                continue;
            }
            let size = usize::try_from(part.size).unwrap_or(usize::MAX);
            if size == 0 || size > MAX_PICTURE_LEN {
                return Err(PictureError::BadSize {
                    index,
                    size: part.size,
                });
            }
            let format = match PictureFormat::try_from(part.format) {
                Ok(PictureFormat::Unspecified) | Err(_) => {
                    return Err(PictureError::UnknownFormat {
                        index,
                        format: part.format,
                    });
                }
                Ok(format) => format,
            };
            if size <= PICTURE_PART_LEN && part.data.len() == size {
                done.push(Some(FetchedPicture {
                    format,
                    data: part.data,
                }));
            } else if size > PICTURE_PART_LEN && part.data.len() == PICTURE_PART_LEN {
                let mut data = BytesMut::with_capacity(size);
                data.extend_from_slice(&part.data);
                open = Some(Open { format, size, data });
            } else {
                return Err(PictureError::BadPart { index });
            }
            continue;
        };
        // A further part of the picture at `index`.
        let left = picture.size - picture.data.len();
        let last = part.data.len() == left;
        let full = part.data.len() == PICTURE_PART_LEN && left > PICTURE_PART_LEN;
        if part.missing || !(last || full) {
            return Err(PictureError::BadPart { index });
        }
        picture.data.extend_from_slice(&part.data);
        if last {
            let Some(picture) = open.take() else {
                continue;
            };
            done.push(Some(FetchedPicture {
                format: picture.format,
                data: picture.data.freeze(),
            }));
        }
    }

    if open.is_some() || done.len() != wanted {
        return Err(PictureError::Incomplete { index: done.len() });
    }
    Ok(done)
}
