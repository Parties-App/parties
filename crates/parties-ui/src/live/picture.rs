//! The user's picture: from the file they chose to the square that is
//! kept.
//!
//! The engine takes a profile picture cropped and encoded: 256 by 256
//! pixels, JPEG or PNG, at most 128 KiB. This module makes that out of the
//! file the user chose and of what the "Adjust your picture" dialog holds.
//! The arithmetic of the square ([`kept_square`]) is apart from the pixels
//! ([`cut`]), so that it is tested without a picture.
//!
//! The decoder and the two encoders are those of the `image` crate, which
//! the window draws pictures with already.
//!
//! A file is untrusted input here as everywhere: it may be none of what its
//! name says. Its length is bounded before it is read
//! ([`MAX_PICTURE_FILE_BYTES`]), its size in pixels before it is decoded
//! ([`MAX_PICTURE_FILE_SIDE`]), and decoding it never takes more memory
//! than [`MAX_DECODE_BYTES`].
//!
//! A camera says in its file how the picture is to be turned (EXIF), and where
//! and when it was taken. The picture is turned when it is read ([`read`]):
//! the window and the encoders go by its pixels alone. For the same reason
//! nothing else of that is in what is kept: [`cut`] makes a new file out of
//! pixels.

use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbImage, RgbaImage};
use parties_proto::limits::MAX_PICTURE_LEN;

use super::effect::ChosenPicture;
use super::limits::{MAX_DECODE_BYTES, MAX_PICTURE_FILE_BYTES, MAX_PICTURE_FILE_SIDE};
use crate::model::{Picture, PictureCrop};
use crate::msg;

/// The sentence for a file that is no picture.
fn not_a_picture() -> String {
    msg::picture_file_unknown().to_owned()
}

/// The qualities a JPEG is tried at, best first, until it fits.
const JPEG_QUALITIES: [u8; 5] = [90, 80, 70, 55, 40];

/// The short side of a picture that was turned, at most, and its quality as a
/// JPEG. At the closest zoom what is seen of that side still has more pixels than
/// a profile picture, whatever shape the picture has. One that has less was
/// smaller in its file.
const TURNED_SIDE: u32 = 1536;
const TURNED_QUALITY: u8 = 92;

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_PICTURE_FILE_SIDE);
    limits.max_image_height = Some(MAX_PICTURE_FILE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    limits
}

fn reader(bytes: &[u8]) -> Result<ImageReader<Cursor<&[u8]>>, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| not_a_picture())?;
    reader.limits(limits());
    Ok(reader)
}

/// The size of a picture in pixels, from the head of its file.
///
/// # Errors
///
/// The sentence the window shows for a file that is no picture, or one
/// with more pixels than the client decodes.
pub fn size_of(bytes: &[u8]) -> Result<(u32, u32), String> {
    let (width, height) = reader(bytes)?
        .into_dimensions()
        .map_err(|_| not_a_picture())?;
    if width == 0 || height == 0 {
        return Err(not_a_picture());
    }
    if width > MAX_PICTURE_FILE_SIDE || height > MAX_PICTURE_FILE_SIDE {
        return Err(msg::picture_file_too_many_pixels(
            width,
            height,
            MAX_PICTURE_FILE_SIDE,
        ));
    }
    Ok((width, height))
}

/// The picture of a file the way up it is to be seen, and its size in pixels.
/// Most files are that already and stay as they are; one that says that it is
/// to be turned becomes a new one.
fn upright(bytes: Vec<u8>) -> Result<(Vec<u8>, (u32, u32)), String> {
    let size = size_of(&bytes)?;
    // A file that does not say is as its pixels lie.
    let orientation = reader(&bytes)?
        .into_decoder()
        .and_then(|mut decoder| decoder.orientation())
        .unwrap_or(Orientation::NoTransforms);
    if orientation == Orientation::NoTransforms {
        return Ok((bytes, size));
    }
    let mut picture = reader(&bytes)?.decode().map_err(|_| not_a_picture())?;
    // Smaller first: turning takes a second picture of the same size.
    let (width, height) = (picture.width(), picture.height());
    if width.min(height) > TURNED_SIDE {
        // The box is as long as the picture: its short side alone bounds it.
        let long = width.max(height);
        picture = if width < height {
            picture.thumbnail(TURNED_SIDE, long)
        } else {
            picture.thumbnail(long, TURNED_SIDE)
        };
    }
    picture.apply_orientation(orientation);
    let mut turned = Vec::new();
    let written = if picture.color().has_alpha() {
        picture.write_with_encoder(PngEncoder::new(&mut turned))
    } else {
        let encoder = JpegEncoder::new_with_quality(&mut turned, TURNED_QUALITY);
        picture.to_rgb8().write_with_encoder(encoder)
    };
    written.map_err(|_| not_a_picture())?;
    Ok((turned, (picture.width(), picture.height())))
}

/// Reads the file the user chose: the picture, upright, and its size in pixels.
///
/// # Errors
///
/// The sentence the window shows for a file that cannot be read, is too
/// long, or is no picture.
pub fn read(path: &Path) -> Result<ChosenPicture, String> {
    bytes_of(path).and_then(picture_of)
}

/// As [`read`], of a file that is there for this alone. It is deleted before
/// anything looks at what was in it: whatever a decoder does with a broken photo,
/// none is left behind.
///
/// # Errors
///
/// As [`read`].
pub fn read_once(path: &Path) -> Result<ChosenPicture, String> {
    let bytes = bytes_of(path);
    // One that stays goes when the shell clears its directory at a start.
    let _ = std::fs::remove_file(path);
    bytes.and_then(picture_of)
}

fn picture_of(bytes: Vec<u8>) -> Result<ChosenPicture, String> {
    let (bytes, size) = upright(bytes)?;
    Ok((Picture::from_bytes(bytes), size))
}

fn bytes_of(path: &Path) -> Result<Vec<u8>, String> {
    let unreadable = || msg::picture_file_unreadable().to_owned();
    let length = std::fs::metadata(path).map_err(|_| unreadable())?.len();
    if length > MAX_PICTURE_FILE_BYTES {
        return Err(msg::picture_file_too_large().to_owned());
    }
    let bytes = std::fs::read(path).map_err(|_| unreadable())?;
    // The file may have grown since it was measured.
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_PICTURE_FILE_BYTES {
        return Err(msg::picture_file_too_large().to_owned());
    }
    Ok(bytes)
}

/// The square of a picture that is kept, in whole pixels: its left edge,
/// its top edge and its side. It lies inside the picture whatever the
/// dialog holds, and is never empty.
pub fn kept_square(crop: &PictureCrop) -> (u32, u32, u32) {
    let (width, height) = (crop.width.max(1), crop.height.max(1));
    let region = crop.region();
    let short = width.min(height);
    // A value that is not a number is nowhere: the whole short side, from
    // the corner.
    let whole = |value: f32, most: u32| {
        if value.is_finite() {
            // In range by the clamp, so the cast cuts nothing off.
            value.round().clamp(0.0, most as f32) as u32
        } else {
            0
        }
    };
    let side = whole(region.side, short).max(1);
    (
        whole(region.x, width - side),
        whole(region.y, height - side),
        side,
    )
}

/// Whether any pixel lets what is behind it through.
pub(super) fn has_transparency(picture: &RgbaImage) -> bool {
    picture.pixels().any(|pixel| pixel.0[3] != u8::MAX)
}

/// The picture on white: what a format without transparency keeps of it.
pub(super) fn on_white(picture: &RgbaImage) -> RgbImage {
    let mut flat = RgbImage::new(picture.width(), picture.height());
    for (from, to) in picture.pixels().zip(flat.pixels_mut()) {
        let alpha = u32::from(from.0[3]);
        for channel in 0..3 {
            let mixed = (u32::from(from.0[channel]) * alpha + 255 * (255 - alpha) + 127) / 255;
            to.0[channel] = u8::try_from(mixed).unwrap_or(u8::MAX);
        }
    }
    flat
}

/// Cuts the square the dialog holds out of its picture, scales it to the
/// side a profile picture has, and encodes it: as a PNG when it has
/// transparency and fits, as a JPEG otherwise, at the best quality that
/// fits a profile picture.
///
/// # Errors
///
/// The sentence the window shows when the file is no picture after all, or
/// cannot be made small enough.
pub fn cut(crop: &PictureCrop) -> Result<Vec<u8>, String> {
    let decoded = reader(&crop.source.bytes)?
        .decode()
        .map_err(|_| not_a_picture())?;
    // The dialog measured the file it shows; the square is cut out of the
    // pixels that are really there.
    let measured = PictureCrop {
        width: decoded.width(),
        height: decoded.height(),
        ..crop.clone()
    };
    let (x, y, side) = kept_square(&measured);
    let saved = PictureCrop::SAVED_SIDE;
    let square: RgbaImage = decoded
        .crop_imm(x, y, side, side)
        .resize_exact(saved, saved, FilterType::CatmullRom)
        .into_rgba8();

    let too_large = || msg::picture_not_small_enough().to_owned();
    if has_transparency(&square) {
        let mut png = Vec::new();
        if DynamicImage::ImageRgba8(square.clone())
            .write_with_encoder(PngEncoder::new(&mut png))
            .is_ok()
            && png.len() <= MAX_PICTURE_LEN
        {
            return Ok(png);
        }
    }
    let flat = on_white(&square);
    for quality in JPEG_QUALITIES {
        let mut jpeg = Vec::new();
        if flat
            .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, quality))
            .is_ok()
            && jpeg.len() <= MAX_PICTURE_LEN
        {
            return Ok(jpeg);
        }
    }
    Err(too_large())
}

#[cfg(test)]
mod tests {
    use image::{ExtendedColorType, ImageEncoder, ImageFormat, Rgb, Rgba};

    use super::*;

    fn crop(width: u32, height: u32) -> PictureCrop {
        PictureCrop::new(Picture::from_bytes(vec![1, 2, 3]), (width, height))
    }

    /// A picture of `width` by `height` pixels as a PNG: red grows to the
    /// right, green downwards, and `alpha` is how solid every pixel is.
    fn png(width: u32, height: u32, alpha: u8) -> Vec<u8> {
        let picture = RgbaImage::from_fn(width, height, |x, y| {
            Rgba([
                u8::try_from(x * 255 / width.max(2).saturating_sub(1)).unwrap_or(u8::MAX),
                u8::try_from(y * 255 / height.max(2).saturating_sub(1)).unwrap_or(u8::MAX),
                40,
                alpha,
            ])
        });
        let mut bytes = Vec::new();
        DynamicImage::ImageRgba8(picture)
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .expect("a PNG");
        bytes
    }

    fn decode(bytes: &[u8]) -> (ImageFormat, RgbaImage) {
        let format = image::guess_format(bytes).expect("a known format");
        let picture = image::load_from_memory(bytes).expect("a picture");
        (format, picture.into_rgba8())
    }

    #[test]
    fn the_whole_short_side_is_kept_around_the_middle() {
        assert_eq!(kept_square(&crop(600, 400)), (100, 0, 400));
        assert_eq!(kept_square(&crop(300, 900)), (0, 300, 300));
        assert_eq!(kept_square(&crop(256, 256)), (0, 0, 256));
    }

    #[test]
    fn zooming_and_moving_keep_the_square_inside_the_picture() {
        // Twice as close, around the middle.
        assert_eq!(
            kept_square(&crop(600, 400).at(200, (0.5, 0.5))),
            (200, 100, 200)
        );
        // Pushed into a corner, the frame stops at the edges.
        assert_eq!(
            kept_square(&crop(600, 400).at(400, (0.0, 0.0))),
            (0, 0, 100)
        );
        assert_eq!(
            kept_square(&crop(600, 400).at(400, (1.0, 1.0))),
            (500, 300, 100)
        );
        // Every place the dialog can reach is a square inside the picture.
        for zoom in [100, 130, 257, 400] {
            for center in [(0.0, 0.0), (0.31, 0.77), (1.0, 0.2), (0.5, 1.0)] {
                for (width, height) in [(601, 399), (17, 1000), (1, 1), (4096, 3)] {
                    let (x, y, side) = kept_square(&crop(width, height).at(zoom, center));
                    assert!(side >= 1, "{width}x{height} at {zoom}");
                    assert!(x + side <= width, "{width}x{height} at {zoom}: {x}+{side}");
                    assert!(y + side <= height, "{width}x{height} at {zoom}: {y}+{side}");
                }
            }
        }
    }

    #[test]
    fn nonsense_in_the_dialog_is_still_a_square_of_the_picture() {
        let mut broken = crop(600, 400);
        broken.center = (f32::NAN, f32::INFINITY);
        broken.zoom = 0;
        let (x, y, side) = kept_square(&broken);
        assert!(side >= 1 && x + side <= 600 && y + side <= 400);
        // A picture that claims no size is one pixel.
        let mut empty = crop(600, 400);
        empty.width = 0;
        empty.height = 0;
        assert_eq!(kept_square(&empty), (0, 0, 1));
    }

    #[test]
    fn a_file_says_its_size_and_what_is_no_picture_is_refused() {
        assert_eq!(size_of(&png(600, 400, 255)), Ok((600, 400)));
        assert_eq!(
            size_of(b"not a picture at all").unwrap_err(),
            not_a_picture()
        );
        assert_eq!(size_of(&[]).unwrap_err(), not_a_picture());
        // The head of a PNG and nothing behind it.
        assert!(size_of(&png(600, 400, 255)[..12]).is_err());
    }

    #[test]
    fn the_kept_square_is_scaled_to_a_profile_picture() {
        let source = Picture::from_bytes(png(600, 400, 255));
        let whole = PictureCrop::new(source.clone(), (600, 400));
        let (format, picture) = decode(&cut(&whole).expect("a picture"));
        // A picture without transparency is a JPEG.
        assert_eq!(format, ImageFormat::Jpeg);
        assert_eq!(
            (picture.width(), picture.height()),
            (PictureCrop::SAVED_SIDE, PictureCrop::SAVED_SIDE)
        );
        // The middle of the picture: the square starts 100 pixels in, so
        // its left edge is as red as a sixth of the way across, and green
        // runs the whole way down.
        let left = picture.get_pixel(1, 128).0;
        let right = picture.get_pixel(254, 128).0;
        assert!((30..=60).contains(&left[0]), "{left:?}");
        assert!((195..=225).contains(&right[0]), "{right:?}");
        assert!(picture.get_pixel(128, 1).0[1] < 12);
        assert!(picture.get_pixel(128, 254).0[1] > 243);

        // Zoomed into the right bottom corner: red and green are both high.
        let corner = PictureCrop::new(source, (600, 400)).at(400, (1.0, 1.0));
        let (_, picture) = decode(&cut(&corner).expect("a picture"));
        let middle = picture.get_pixel(128, 128).0;
        assert!(middle[0] > 220 && middle[1] > 210, "{middle:?}");
    }

    #[test]
    fn a_picture_with_transparency_stays_a_png() {
        let source = Picture::from_bytes(png(300, 300, 128));
        let cut = cut(&PictureCrop::new(source, (300, 300))).expect("a picture");
        assert!(cut.len() <= MAX_PICTURE_LEN);
        let (format, picture) = decode(&cut);
        assert_eq!(format, ImageFormat::Png);
        assert_eq!(picture.get_pixel(10, 10).0[3], 128);
    }

    #[test]
    fn a_picture_that_does_not_compress_still_fits() {
        // Noise: a pattern no encoder finds anything in.
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let noise = RgbaImage::from_fn(512, 512, |_, _| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let bytes = state.to_le_bytes();
            Rgba([bytes[0], bytes[1], bytes[2], 255])
        });
        let mut bytes = Vec::new();
        DynamicImage::ImageRgba8(noise)
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .expect("a PNG");
        let source = Picture::from_bytes(bytes);
        let cut = cut(&PictureCrop::new(source, (512, 512))).expect("a picture");
        assert!(cut.len() <= MAX_PICTURE_LEN, "{} bytes", cut.len());
        let (_, picture) = decode(&cut);
        assert_eq!(picture.width(), PictureCrop::SAVED_SIDE);
    }

    #[test]
    fn the_dialog_may_be_wrong_about_the_size_of_the_file() {
        // The dialog says 6000 by 4000; the file is 60 by 40.
        let source = Picture::from_bytes(png(60, 40, 255));
        let wrong = PictureCrop::new(source, (6000, 4000)).at(300, (0.9, 0.9));
        let (_, picture) = decode(&cut(&wrong).expect("a picture"));
        assert_eq!(picture.height(), PictureCrop::SAVED_SIDE);
        // What is no picture is said so, not cut.
        let nothing = PictureCrop::new(Picture::from_bytes(vec![0; 64]), (10, 10));
        assert_eq!(cut(&nothing).unwrap_err(), not_a_picture());
    }

    /// When a photo was taken, and at what latitude, as its file says it.
    const TAKEN: &[u8] = b"2026:12:27 18:41:05\0";
    const LATITUDE: [u8; 24] = *b"\x35\0\0\0\x01\0\0\0\x36\0\0\0\x01\0\0\0\x37\0\0\0\x01\0\0\0";

    /// What a camera writes into its file: how the picture is to be turned,
    /// when it was taken, and where.
    fn camera_notes(orientation: u8) -> Vec<u8> {
        let number = |value: usize| u32::try_from(value).expect("a small one").to_le_bytes();
        let entry = |tag: u16, kind: u16, count: usize, value: [u8; 4]| {
            let (tag, kind, count) = (tag.to_le_bytes(), kind.to_le_bytes(), number(count));
            [&tag[..], &kind[..], &count[..], &value[..]].concat()
        };
        // The three entries end at 50. After them come the time, the entry of
        // the place, and the place.
        let (time_at, place_at) = (50, 50 + TAKEN.len());
        let latitude_at = place_at + 18;
        [
            b"II\x2a\0\x08\0\0\0\x03\0".to_vec(),
            entry(0x0112, 3, 1, [orientation, 0, 0, 0]),
            entry(0x0132, 2, TAKEN.len(), number(time_at)),
            entry(0x8825, 4, 1, number(place_at)),
            vec![0; 4],
            TAKEN.to_vec(),
            vec![1, 0],
            entry(0x0002, 5, 3, number(latitude_at)),
            vec![0; 4],
            LATITUDE.to_vec(),
        ]
        .concat()
    }

    /// A photo whose pixels lie red on the left and blue on the right.
    fn photo(width: u32, height: u32, notes: Vec<u8>) -> Vec<u8> {
        let lying = RgbImage::from_fn(width, height, |x, _| {
            Rgb(if x < width / 2 {
                [255, 0, 0]
            } else {
                [0, 0, 255]
            })
        });
        let mut bytes = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 95);
        encoder.set_exif_metadata(notes).expect("it takes EXIF");
        encoder
            .write_image(&lying, width, height, ExtendedColorType::Rgb8)
            .expect("a JPEG");
        bytes
    }

    fn chosen(bytes: &[u8]) -> (Picture, (u32, u32)) {
        let (bytes, size) = upright(bytes.to_vec()).expect("a picture");
        (Picture::from_bytes(bytes), size)
    }

    fn has(bytes: &[u8], what: &[u8]) -> bool {
        bytes.windows(what.len()).any(|part| part == what)
    }

    #[test]
    fn a_photo_is_adjusted_and_kept_the_way_up_it_was_taken() {
        let red = |pixel: &Rgba<u8>| pixel.0[0] > 180 && pixel.0[2] < 80;
        let blue = |pixel: &Rgba<u8>| pixel.0[2] > 180 && pixel.0[0] < 80;
        // As it lies: what the dialog shows is the file itself.
        let lying = photo(400, 200, camera_notes(1));
        let (picture, size) = chosen(&lying);
        assert_eq!((picture.bytes.as_ref(), size), (&lying[..], (400, 200)));

        // A quarter clockwise: what was on the left is on top.
        let (picture, size) = chosen(&photo(400, 200, camera_notes(6)));
        assert_eq!(size, (200, 400));
        let (_, shown) = decode(&picture.bytes);
        assert_eq!((shown.width(), shown.height()), size);
        assert!(red(shown.get_pixel(100, 20)) && blue(shown.get_pixel(100, 380)));
        let whole = PictureCrop::new(picture, size);
        let (_, kept) = decode(&cut(&whole).expect("a picture"));
        assert!(red(kept.get_pixel(128, 10)) && blue(kept.get_pixel(128, 245)));
    }

    #[test]
    fn nothing_of_where_and_when_a_photo_was_taken_is_uploaded() {
        for orientation in [1, 6] {
            let file = photo(400, 200, camera_notes(orientation));
            assert!(has(&file, TAKEN) && has(&file, &LATITUDE) && has(&file, b"Exif"));
            let (picture, size) = chosen(&file);
            let kept = cut(&PictureCrop::new(picture, size)).expect("a picture");
            for what in [TAKEN, &LATITUDE, b"Exif"] {
                assert!(!has(&kept, what), "{what:?} at {orientation}");
            }
            let mut decoder = reader(&kept)
                .expect("a picture")
                .into_decoder()
                .expect("a picture");
            assert_eq!(decoder.exif_metadata().expect("it is read"), None);
        }
    }

    #[test]
    fn a_large_photo_that_is_turned_is_kept_no_larger_than_it_is_of_use() {
        for ((width, height), orientation, turned) in [
            // The shape of most photos, one that is longer than two to one, and
            // one that stood in its file and lies now.
            ((3200, 2400), 8, (TURNED_SIDE, 2048)),
            ((4000, 1800), 6, (TURNED_SIDE, 3413)),
            ((1800, 4000), 6, (3413, TURNED_SIDE)),
            // Long and of no more pixels than are of use: none is lost.
            ((3000, 1100), 8, (1100, 3000)),
        ] {
            let (picture, size) = chosen(&photo(width, height, camera_notes(orientation)));
            assert_eq!(size, turned);
            assert_eq!(size_of(&picture.bytes), Ok(size));
            // The closest the user may look at it.
            let closest = PictureCrop::new(picture, size).at(PictureCrop::ZOOM_MAX, (0.5, 0.5));
            let seen = kept_square(&closest).2;
            assert!(seen >= PictureCrop::SAVED_SIDE, "{seen} of {size:?}");
        }
    }
}
