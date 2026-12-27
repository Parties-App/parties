//! Pictures a fixture has without a folder of pictures, and what it knows about
//! one.

use crate::model::{Picture, PictureCrop};

/// A picture that is always there, pictures folder or not: a low sun in
/// a night sky, wider than tall, so that a crop of it has something to
/// leave out.
pub fn sample_picture() -> Picture {
    Picture::from_bytes(include_bytes!("sample-picture.png").as_slice())
}

/// The size a PNG file says it has; a square for anything else, which a
/// fixture has no decoder for.
pub(super) fn picture_size(picture: &Picture) -> (u32, u32) {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    let bytes = &picture.bytes;
    let field = |at: usize| {
        bytes
            .get(at..at + 4)
            .and_then(|field| field.try_into().ok())
            .map(u32::from_be_bytes)
    };
    // The header chunk is the first one: its length and name, then the
    // width and the height.
    if bytes.starts_with(SIGNATURE)
        && bytes.get(12..16) == Some(b"IHDR".as_slice())
        && let (Some(width), Some(height)) = (field(16), field(20))
    {
        return (width, height);
    }
    (PictureCrop::SAVED_SIDE, PictureCrop::SAVED_SIDE)
}

/// The dialog that adjusts `source`, on the whole picture.
pub fn crop_of(source: Picture) -> PictureCrop {
    let size = picture_size(&source);
    PictureCrop::new(source, size)
}
