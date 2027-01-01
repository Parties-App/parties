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
};

use image::{ImageFormat, ImageReader, Limits, RgbaImage, imageops::thumbnail};
use lurq::images::ImageData;
use parties_plugin_api::limits::MAX_PICTURE_SIDE;
use parties_proto::picture::{png_size, webp_size};

use super::{Job, PixelSize, wishes::Wanted};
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
        one_turn(&board);
    }
}

/// Lets go of what is of no use any more, makes one picture, and has all drawn
/// that changed.
fn one_turn(board: &Arc<Board>) {
    board.lets_go_of_pictures();
    let wanted = wanted(board, || {});
    let job = locked(&board.pictures).next(&wanted);
    if let Some(job) = job {
        let pixels = made(&job);
        let wanted = self::wanted(board, || {});
        locked(&board.pictures).take(&job, pixels, &wanted);
        look_after(board);
    }
    board.draws_changed_pictures();
}

/// What is to be made of the pictures of `board`. The window draws meanwhile: what
/// it asks for is held for as long as it takes to hand over the news and to look
/// at one file, and never for as long as it takes to go through all wishes. What
/// it wishes meanwhile has the board stand in the line again. After each file
/// `looked` is called: there the window can come in between.
fn wanted(board: &Board, looked: impl Fn()) -> Vec<Wanted> {
    let news = locked(&board.wishes).news();
    let mut wished = locked(&board.wished);
    wished.hear(news);
    wished.wanted(|picture| {
        let version = locked(&board.pictures).version_of(picture);
        looked();
        version
    })
}

/// `None` for a file that is no picture. A decoder that panics over one says
/// that as well, and the thread goes on.
fn made(job: &Job) -> Option<ImageData> {
    survived(|| decoded(&job.bytes, job.size))
}

pub(in crate::components::plugin_page) fn survived<T>(
    work: impl FnOnce() -> Option<T>,
) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok().flatten()
}

/// The size the header of a file states. `None` when it is neither a PNG nor
/// a WebP, or it or a frame in it is larger than a picture can be.
pub(super) fn size_of(file: &[u8]) -> Option<PixelSize> {
    let has_no_frames = png_size(file).is_some();
    stated_by(file).filter(|_| has_no_frames || has_small_frames(file))
}

fn stated_by(file: &[u8]) -> Option<PixelSize> {
    let (width, height) = png_size(file).or_else(|| webp_size(file))?;
    let is_possible = |side| (1..=MAX_PICTURE_SIDE).contains(&side);
    (is_possible(width) && is_possible(height)).then_some((width, height))
}

/// Whether every frame of a WebP is as large at most as a picture can be. The
/// header of the file can state less, and its decoder makes all the room for a
/// lossy frame, 400 MB at most, before it compares the two.
fn has_small_frames(file: &[u8]) -> bool {
    const HEADER: &[u8; 12] = b"RIFF\0\0\0\0WEBP";
    let is_small = |chunk: &[u8]| {
        let begins = chunk.get(..18).unwrap_or(chunk);
        let is_frame = chunk.starts_with(b"VP8 ");
        !is_frame || stated_by(&[HEADER, begins].concat()).is_some()
    };
    let mut frames = chunks(file.get(HEADER.len()..).unwrap_or_default());
    frames.all(|chunk| {
        // A picture of one that moves has a chunk around it, with 16 bytes of
        // its own.
        let within = chunk.starts_with(b"ANMF").then(|| chunk.get(24..));
        is_small(chunk) && chunks(within.flatten().unwrap_or_default()).all(is_small)
    })
}

/// The chunks of a WebP: a name, the length in four bytes, and as much, padded to
/// an even length.
fn chunks(mut file: &[u8]) -> impl Iterator<Item = &[u8]> {
    std::iter::from_fn(move || {
        let len: [u8; 4] = file.get(4..8)?.try_into().ok()?;
        let len = usize::try_from(u32::from_le_bytes(len)).ok()?;
        let end = len.saturating_add(8).min(file.len());
        let chunk = &file[..end];
        file = file.get(end + len % 2..).unwrap_or_default();
        Some(chunk)
    })
}

fn decoded(file: &[u8], size: PixelSize) -> Option<ImageData> {
    let format = if png_size(file).is_some() {
        ImageFormat::Png
    } else {
        ImageFormat::WebP
    };
    let mut reader = ImageReader::with_format(Cursor::new(file), format);
    // What else a decoder makes room for is not in the header either.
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
    use std::{
        cell::Cell,
        time::{Duration, Instant},
    };

    use parties_plugin_api::page::Picture;

    use super::*;
    use crate::{
        components::plugin_page::{board::PageBoard, pictures::wishes::Wish},
        fixtures::plugin_pages::{Thing, cover},
    };

    /// Another thread has to do something first. It fails instead of waiting for
    /// ever.
    const AT_MOST: Duration = Duration::from_secs(60);

    fn wait_for(what: &str, is_so: impl Fn() -> bool) {
        let started = Instant::now();
        while !is_so() {
            assert!(started.elapsed() < AT_MOST, "never: {what}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// A page of two pictures. Their files are there, and the thread was not told:
    /// it looks at the board for the first time when something else tells it.
    fn two_pictures() -> (PageBoard, [Picture; 2]) {
        let pictures = ["one.png", "two.png"].map(|name| Picture::Packed(name.to_owned()));
        let page = Thing::row("root")
            .holding([Thing::image("1", "one.png"), Thing::image("2", "two.png")]);
        let board = PageBoard::alone(|_| true);
        board.show(&page.page());
        for picture in &pictures {
            let file = cover(20, [1, 2, 3], [4, 5, 6]);
            locked(&board.board().pictures).set(picture, Some(file));
        }
        (board, pictures)
    }

    #[test]
    fn the_window_draws_while_the_thread_looks_and_what_it_wishes_then_is_made() {
        let (board, pictures) = two_pictures();
        let wish = |at: usize| Wish {
            picture: pictures[at].clone(),
            size: (20, 20),
        };
        // As long as this is held the thread is about to go through all wishes.
        let looks = locked(&board.board().wished);
        board.wishes(1, wish(0));
        wait_for("that the thread looks", || {
            let wishes = board.board().wishes.try_lock();
            wishes.is_ok_and(|wishes| !wishes.has_news())
        });
        let (drawn, is_drawn) = channel();
        let (window, second) = (board.clone(), wish(1));
        thread::spawn(move || {
            assert_eq!(window.size_of(&second.picture), Some((20, 20)));
            window.pixels(&second.picture, None);
            window.wishes(2, second);
            window.wishes_none(3);
            drawn.send(()).expect("somebody waits for it");
        });
        let is_drawn = is_drawn.recv_timeout(AT_MOST);
        assert!(is_drawn.is_ok(), "the window waits for the thread");
        drop(looks);
        wait_for("both pictures", || board.picture_bytes() == 2 * 20 * 20 * 4);
    }

    #[test]
    fn the_window_draws_between_two_files_the_thread_looks_at() {
        let (board, pictures) = two_pictures();
        for (of, picture) in (0..).zip(&pictures) {
            let (picture, size) = (picture.clone(), (20, 20));
            locked(&board.board().wishes).wish(of, Wish { picture, size });
        }
        let looked = Cell::new(0);
        let wanted = wanted(board.board(), || {
            looked.set(looked.get() + 1);
            let (drawn, is_drawn) = channel();
            let (window, picture) = (board.clone(), pictures[0].clone());
            thread::spawn(move || {
                window.pixels(&picture, None);
                drawn.send(window.size_of(&picture))
            });
            let drawn = is_drawn.recv_timeout(AT_MOST);
            assert_eq!(drawn, Ok(Some((20, 20))), "the window waits");
        });
        assert_eq!((wanted.len(), looked.get()), (2, 2));
    }

    #[test]
    fn a_decoder_that_panics_says_that_it_is_no_picture() {
        assert_eq!(survived::<()>(|| panic!("a broken file")), None);
        assert_eq!(survived(|| Some(1)), Some(1));
    }

    fn png(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        file_of(ImageFormat::Png, width, height, pixel)
    }

    fn file_of(
        format: ImageFormat,
        width: u32,
        height: u32,
        pixel: impl Fn(u32, u32) -> [u8; 4],
    ) -> Vec<u8> {
        let pixels = RgbaImage::from_fn(width, height, |x, y| image::Rgba(pixel(x, y)));
        let mut file = Cursor::new(Vec::new());
        (pixels.write_to(&mut file, format)).expect("it is written");
        file.into_inner()
    }

    #[test]
    fn the_decoder_has_a_limit_of_its_own() {
        for format in [ImageFormat::Png, ImageFormat::WebP] {
            let line = |width| file_of(format, width, 1, |_, _| [1, 2, 3, 4]);
            let has_one = |width| decoded(&line(width), (1, 1)).is_some();
            assert!(has_one(MAX_PICTURE_SIDE), "{format:?}");
            assert!(!has_one(MAX_PICTURE_SIDE + 1), "{format:?}");
        }
    }

    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let len = u32::try_from(data.len()).expect("it is short");
        let padding = &[0][..data.len() % 2];
        [kind, &len.to_le_bytes()[..], data, padding].concat()
    }

    /// A WebP whose header says that it has 4 by 4 pixels.
    fn webp_of(chunks: &[Vec<u8>]) -> Vec<u8> {
        let header = chunk(b"VP8X", &[0, 0, 0, 0, 3, 0, 0, 3, 0, 0]);
        let data = [&b"WEBP"[..], &header, &chunks.concat()].concat();
        chunk(b"RIFF", &data)
    }

    #[test]
    fn a_frame_larger_than_the_header_of_its_file_says_is_none() {
        let lossy = |side: u16| {
            let [low, high] = side.to_le_bytes();
            let header = [0x10, 0, 0, 0x9D, 0x01, 0x2A, low, high, low, high];
            chunk(b"VP8 ", &[&header[..], &[0; 64]].concat())
        };
        let odd = chunk(b"ALPH", &[0; 3]);
        let moving = |frame: Vec<u8>| chunk(b"ANMF", &[vec![0; 16], odd.clone(), frame].concat());
        for (side, is_small) in [(4, true), (4096, true), (4097, false), (16383, false)] {
            for frame in [lossy(side), moving(lossy(side))] {
                let file = webp_of(&[odd.clone(), frame]);
                assert_eq!(size_of(&file), is_small.then_some((4, 4)), "{side}");
                for len in 0..file.len() {
                    // It is no more than cut anywhere, and nothing panics.
                    let _ = size_of(&file[..len]);
                }
            }
        }
        let large = file_of(ImageFormat::WebP, 300, 5, |_, _| [1, 2, 3, 4]);
        // Its only chunk, behind the header of the file.
        let file = webp_of(&[large[12..].to_vec()]);
        assert_eq!(size_of(&file), Some((4, 4)));
        assert!(decoded(&file, (4, 4)).is_none());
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
