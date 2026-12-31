//! Decodes the pictures of all pages on one thread of its own, one after the
//! other: so what a file takes while it is decoded, up to twice the four bytes
//! a pixel of [`MAX_PICTURE_SIDE`] squared and its small copy, is there once
//! and not for each page. The pages take turns by the picture.

use std::{
    io::Cursor,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, OnceLock, Weak,
        atomic::Ordering,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

use image::{ImageFormat, ImageReader, Limits, RgbaImage, imageops::thumbnail};
use lurq::images::ImageData;
use parties_plugin_api::limits::MAX_PICTURE_SIDE;
use parties_proto::picture::{png_size, webp_size};

use super::{Job, PixelSize};
use crate::components::plugin_page::board::{Board, locked};

/// The most memory the decoder of a file takes for its pixels: those of the
/// largest picture, at 16 bits a channel.
const MAX_DECODING_BYTES: u64 = 8 * MAX_PICTURE_SIDE as u64 * MAX_PICTURE_SIDE as u64;

/// Has the pictures `board` waits for decoded, if there are any. That is found
/// out on the thread that does it: what tells this may be the window's.
pub(in crate::components::plugin_page) fn look_after(board: &Arc<Board>) {
    // It stands in the line once, however often it is told.
    if board.is_in_line.swap(true, Ordering::AcqRel) {
        return;
    }
    let stands = worker().is_some_and(|line| line.send(Arc::downgrade(board)).is_ok());
    if !stands {
        board.is_in_line.store(false, Ordering::Release);
    }
}

/// The line of the thread. `None` when the system gave none: then the
/// places of the pictures stay empty.
fn worker() -> Option<&'static Sender<Weak<Board>>> {
    static LINE: OnceLock<Option<Sender<Weak<Board>>>> = OnceLock::new();
    let line = LINE.get_or_init(|| {
        let (line, boards) = channel();
        let thread = thread::Builder::new().name("page-pictures".to_owned());
        thread.spawn(move || work(&boards)).ok().map(|_| line)
    });
    line.as_ref()
}

fn work(boards: &Receiver<Weak<Board>>) {
    for board in boards {
        let Some(board) = board.upgrade() else {
            continue;
        };
        board.is_in_line.store(false, Ordering::Release);
        let rest = one_turn(&board);
        drop(board);
        thread::sleep(rest);
    }
}

/// Draws the pictures anew that changed, or else makes one. It answers with how
/// long the window is to be left alone after that: thousands of nodes may show
/// one picture, and a plugin can change it as often as it likes.
fn one_turn(board: &Arc<Board>) -> Duration {
    let changed = locked(&board.pictures).changes();
    if !changed.is_empty() {
        look_after(board);
        return board.draw_anew(&changed);
    }
    let job = locked(&board.pictures).next();
    if let Some(job) = job {
        let pixels = made(&job);
        locked(&board.pictures).take(&job, pixels);
        look_after(board);
    }
    Duration::ZERO
}

/// `None` for a file that is no picture. A decoder that panics over one says
/// that as well, and the thread goes on.
fn made(job: &Job) -> Option<ImageData> {
    survived(|| decoded(&job.bytes, job.size))
}

fn survived<T>(work: impl FnOnce() -> Option<T>) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok().flatten()
}

/// The size the header of a file states. `None` when it is neither a PNG nor
/// a WebP, or larger than a picture can be.
pub(super) fn size_of(file: &[u8]) -> Option<PixelSize> {
    let (width, height) = png_size(file).or_else(|| webp_size(file))?;
    let is_possible = |side| (1..=MAX_PICTURE_SIDE).contains(&side);
    (is_possible(width) && is_possible(height)).then_some((width, height))
}

fn decoded(file: &[u8], size: PixelSize) -> Option<ImageData> {
    let format = if png_size(file).is_some() {
        ImageFormat::Png
    } else {
        ImageFormat::WebP
    };
    let mut reader = ImageReader::with_format(Cursor::new(file), format);
    // What is in a file can be larger than its header says.
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_PICTURE_SIDE);
    limits.max_image_height = Some(MAX_PICTURE_SIDE);
    limits.max_alloc = Some(MAX_DECODING_BYTES);
    reader.limits(limits);
    let picture = reader.decode().ok()?;
    let is_seen_through = picture.color().has_alpha();
    let mut pixels = picture.into_rgba8();
    if pixels.dimensions() != size {
        if is_seen_through {
            shade(&mut pixels);
        }
        pixels = thumbnail(&pixels, size.0, size.1);
        if is_seen_through {
            unshade(&mut pixels);
        }
    }
    let (width, height) = pixels.dimensions();
    Some(ImageData::from_rgba(pixels.into_raw(), width, height))
}

/// Each colour by how much of it is seen, so that a pixel nobody sees gives
/// nothing of its colour to those beside it when they are put together.
fn shade(pixels: &mut RgbaImage) {
    for pixel in pixels.pixels_mut() {
        let [colors @ .., seen] = &mut pixel.0;
        for color in colors {
            *color = (u16::from(*color) * u16::from(*seen) / 255) as u8;
        }
    }
}

/// The other way round.
fn unshade(pixels: &mut RgbaImage) {
    for pixel in pixels.pixels_mut() {
        let [colors @ .., seen] = &mut pixel.0;
        for color in colors {
            let whole = u16::from(*color) * 255 / u16::from(*seen).max(1);
            *color = whole.min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use parties_plugin_api::page::{Difference, Picture};

    use super::*;
    use crate::components::plugin_page::{PageBoard, PageGiven};
    use crate::fixtures::plugin_pages::{cover, hostile::one_picture_everywhere};

    #[test]
    fn a_picture_in_many_places_leaves_the_window_time_before_the_next() {
        let board = PageBoard::new(PageGiven {
            time: Arc::new(|| None),
            texts: Arc::new(crate::fixtures::plugin_pages::Told::default()),
            touch: false,
            acts: Arc::new(|_| {}),
        });
        let page = one_picture_everywhere("it.png");
        let _ = board.show(&page, &Difference::default());
        let board = board.board();
        assert_eq!(one_turn(board), Duration::ZERO);
        let picture = Picture::Packed("it.png".to_owned());
        locked(&board.pictures).set(&picture, Some(cover(4, [1, 2, 3], [4, 5, 6])));
        // Drawing 1,999 nodes takes some 80 ms.
        assert!(one_turn(board) >= Duration::from_millis(200));
        assert_eq!(one_turn(board), Duration::ZERO);
    }

    #[test]
    fn a_decoder_that_panics_says_that_it_is_no_picture() {
        assert_eq!(survived::<()>(|| panic!("a broken file")), None);
        assert_eq!(survived(|| Some(1)), Some(1));
    }

    fn png(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let pixels = RgbaImage::from_fn(width, height, |x, y| image::Rgba(pixel(x, y)));
        let mut file = Cursor::new(Vec::new());
        (pixels.write_to(&mut file, ImageFormat::Png)).expect("it is written");
        file.into_inner()
    }

    #[test]
    fn a_picture_larger_than_one_can_be_is_none_by_its_header() {
        let line = |width| png(width, 1, |_, _| [0; 4]);
        assert_eq!(
            size_of(&line(MAX_PICTURE_SIDE)),
            Some((MAX_PICTURE_SIDE, 1))
        );
        assert_eq!(size_of(&line(MAX_PICTURE_SIDE + 1)), None);
    }

    #[test]
    fn what_nobody_sees_gives_nothing_of_its_colour_when_a_picture_shrinks() {
        let red_beside_nothing = png(2, 2, |x, _| match x {
            0 => [250, 0, 0, 255],
            _ => [0, 250, 0, 0],
        });
        let small = decoded(&red_beside_nothing, (1, 1)).expect("a picture");
        let [red, green, blue, seen] = small.data()[..] else {
            panic!("one pixel");
        };
        assert!(red > 240 && green == 0 && blue == 0, "{red} {green} {blue}");
        assert!((120..=135).contains(&seen), "{seen}");
    }
}
