//! The pictures of a page: their files, and what was made of them to be drawn.
//!
//! A picture is decoded away from the window's thread ([`decoding`]) to the
//! size it is shown at in pixels of the screen, and no larger than it is. All
//! that was made for a page has [`MAX_PAGE_PIXEL_BYTES`]; what finds no room
//! there stays a grey field, and is tried again whenever there is more. A file
//! that takes the place of another one is drawn once it is decoded, and until
//! then the old one stands. What the page does not name any more goes at once.
//! What shows a picture says so as a wish ([`wishes`]).

pub(super) mod decoding;
pub(super) mod wishes;

use std::collections::{HashMap, HashSet};

use lurq::images::ImageData;
use parties_plugin_api::page::{Names, Picture};
use parties_proto::bytes::Bytes;

use self::wishes::Wanted;

/// What all pixels made for a page take at most
/// (`docs/architecture/21-plugins.md` section 5.2).
pub(super) const MAX_PAGE_PIXEL_BYTES: usize = 64 * 1024 * 1024;
/// In how many sizes one picture is made. When it is shown in more, the
/// smallest of them are drawn from the next larger one.
const MAX_SIZES: usize = 4;

/// A width and a height in pixels.
pub(super) type PixelSize = (u32, u32);

/// What there is to draw of a picture.
#[derive(Clone)]
pub(super) enum Pixels {
    /// No such file, or one that is no picture: its place is empty.
    Nothing,
    /// There is a file, and its pixels are not made: a grey field.
    Later,
    Here(ImageData),
}

/// See the module.
#[derive(Default)]
pub(super) struct Pictures {
    files: HashMap<Picture, File>,
    /// The newest version a file got.
    versions: u64,
    /// Those that are to be drawn otherwise since [`Pictures::changes`].
    changed: HashSet<Picture>,
}

struct File {
    bytes: Bytes,
    version: u64,
    /// `None` when it cannot be read.
    size: Option<PixelSize>,
    made: Vec<Made>,
}

/// Pixels of a file, perhaps of the one before it.
struct Made {
    version: u64,
    pixels: ImageData,
}

/// One picture to decode to one size.
pub(super) struct Job {
    pub picture: Picture,
    pub bytes: Bytes,
    pub size: PixelSize,
    version: u64,
}

impl Pictures {
    /// Lets go of every picture that none of `pages` names.
    pub fn keep(&mut self, pages: &[Names<'_>]) {
        let is_named = |picture: &Picture, names: &Names<'_>| match picture {
            Picture::Packed(path) => names.packed.contains(&**path),
            Picture::Given(name) => names.given.contains(&**name),
        };
        self.files
            .retain(|picture, _| pages.iter().any(|names| is_named(picture, names)));
        let files = &self.files;
        self.changed.retain(|picture| files.contains_key(picture));
    }

    /// What is to be drawn otherwise since this was asked before.
    pub fn changes(&mut self) -> HashSet<Picture> {
        std::mem::take(&mut self.changed)
    }

    pub fn set(&mut self, picture: &Picture, bytes: Option<Bytes>) {
        let Some(bytes) = bytes else {
            if self.files.remove(picture).is_some() {
                self.changed.insert(picture.clone());
            }
            return;
        };
        if self
            .files
            .get(picture)
            .is_some_and(|had| had.bytes == bytes)
        {
            return;
        }
        // What was made of the file before stands until the new pixels do.
        let had = self.files.remove(picture);
        let (had_size, made) = had.map_or_else(Default::default, |had| (had.size, had.made));
        self.versions += 1;
        let file = File {
            size: decoding::size_of(&bytes),
            bytes,
            version: self.versions,
            made,
        };
        let is_drawn_alike = !file.made.is_empty() && had_size == file.size;
        self.files.insert(picture.clone(), file);
        if !is_drawn_alike {
            self.changed.insert(picture.clone());
        }
    }

    pub fn size_of(&self, picture: &Picture) -> Option<PixelSize> {
        self.files.get(picture)?.size
    }

    /// The version and the size of a file that can be read.
    fn version_of(&self, picture: &Picture) -> Option<(u64, PixelSize)> {
        let file = self.files.get(picture)?;
        Some((file.version, file.size?))
    }

    /// The pixels to draw `picture` with in a place of `size`, or as large as
    /// there are when it is not known yet.
    pub fn pixels(&self, picture: &Picture, size: Option<PixelSize>) -> Pixels {
        let Some(file) = self.files.get(picture) else {
            return Pixels::Nothing;
        };
        let Some(of_file) = file.size else {
            return Pixels::Nothing;
        };
        let wanted = size.map_or(of_file, |place| covering(of_file, place));
        let largest = file.made.iter().max_by_key(|made| made.width());
        let near = file.made.iter().filter(|made| made.width() >= wanted.0);
        let best = near.min_by_key(|made| made.width()).or(largest);
        best.map_or(Pixels::Later, |made| Pixels::Here(made.pixels.clone()))
    }

    /// Lets go of the sizes nobody wishes any more, and says what is to be made
    /// next: what is `wanted`, is not there and has room. Of a file that is
    /// another one by now nothing is made: whoever brought it has the thread look
    /// again.
    fn next(&mut self, wanted: &[Wanted]) -> Option<Job> {
        for one in wanted {
            if let Some(file) = self.files.get_mut(&one.picture) {
                file.let_go_of_others(one);
            }
        }
        let held = self.held_bytes();
        wanted.iter().find_map(|one| {
            let file = self.files.get(&one.picture)?;
            if file.version != one.version {
                return None;
            }
            let is_made = |size| (file.made.iter()).any(|made| made.is(file.version, size));
            let stays = held - file.going_bytes(&one.sizes);
            let has_room = |size| stays + bytes_of(size) <= MAX_PAGE_PIXEL_BYTES;
            let size = (one.sizes.iter()).find(|size| !is_made(**size) && has_room(**size))?;
            Some(Job {
                picture: one.picture.clone(),
                bytes: file.bytes.clone(),
                size: *size,
                version: file.version,
            })
        })
    }

    /// Takes what became of `job`, if that is of use: the file may have changed
    /// meanwhile, and so may what is `wanted`.
    fn take(&mut self, job: &Job, pixels: Option<ImageData>, wanted: &[Wanted]) {
        let held = self.held_bytes();
        let file = self.files.get_mut(&job.picture);
        let Some(file) = file.filter(|file| file.version == job.version) else {
            return;
        };
        let Some(pixels) = pixels else {
            file.size = None;
            file.made.clear();
            self.changed.insert(job.picture.clone());
            return;
        };
        let mut wanted = wanted.iter();
        let sizes = wanted.find(|one| one.picture == job.picture && one.version == job.version);
        let Some(sizes) = sizes.map(|one| &one.sizes[..]) else {
            return;
        };
        let stays = held - file.going_bytes(sizes);
        if !sizes.contains(&job.size) || stays + bytes_of(job.size) > MAX_PAGE_PIXEL_BYTES {
            return;
        }
        file.made.retain(|made| made.is_one_of(job.version, sizes));
        file.made.push(Made {
            version: job.version,
            pixels,
        });
        self.changed.insert(job.picture.clone());
    }

    pub fn held_bytes(&self) -> usize {
        let made = self.files.values().flat_map(|file| &file.made);
        made.map(Made::bytes).sum()
    }
}

impl File {
    /// Once it is there in all sizes that are wanted, no other one is of use.
    fn let_go_of_others(&mut self, wanted: &Wanted) {
        let is_made = |size: &PixelSize| self.made.iter().any(|made| made.is(self.version, *size));
        if wanted.version == self.version && wanted.sizes.iter().all(is_made) {
            let version = self.version;
            (self.made).retain(|made| made.is_one_of(version, &wanted.sizes));
        }
    }

    /// What those pixels take that go when new ones come: of a file before this
    /// one, and of other sizes than these.
    fn going_bytes(&self, sizes: &[PixelSize]) -> usize {
        let made = self.made.iter();
        let goes = made.filter(|made| !made.is_one_of(self.version, sizes));
        goes.map(Made::bytes).sum()
    }
}

impl Made {
    fn width(&self) -> u32 {
        self.pixels.width()
    }

    fn size(&self) -> PixelSize {
        (self.pixels.width(), self.pixels.height())
    }

    fn is(&self, version: u64, size: PixelSize) -> bool {
        self.version == version && self.size() == size
    }

    fn is_one_of(&self, version: u64, sizes: &[PixelSize]) -> bool {
        self.version == version && sizes.contains(&self.size())
    }

    fn bytes(&self) -> usize {
        bytes_of(self.size())
    }
}

/// The largest first, each once, and at most [`MAX_SIZES`].
fn in_order(sizes: &mut Vec<PixelSize>) {
    sizes.sort_unstable_by(|one, other| other.cmp(one));
    sizes.dedup();
    sizes.truncate(MAX_SIZES);
}

/// Four bytes each.
fn bytes_of((width, height): PixelSize) -> usize {
    4 * width as usize * height as usize
}

/// The size a picture of `of_file` is made in to cover a `place`, and never
/// larger than it is.
fn covering((width, height): PixelSize, place: PixelSize) -> PixelSize {
    let share = |place: u32, side: u32| f64::from(place) / f64::from(side.max(1));
    let scale = share(place.0, width).max(share(place.1, height));
    let scaled = |side: u32| ((f64::from(side) * scale).ceil() as u32).clamp(1, side.max(1));
    (scaled(width), scaled(height))
}

#[cfg(test)]
mod tests {
    use super::{
        wishes::{Wish, Wished, Wishes},
        *,
    };
    use crate::fixtures::plugin_pages::cover;

    /// What the page and the thread have, without a window and a thread.
    #[derive(Default)]
    struct Desk {
        pictures: Pictures,
        wishes: Wishes,
        wished: Wished,
    }

    impl Desk {
        fn wanted(&mut self) -> Vec<Wanted> {
            self.wished.hear(self.wishes.news());
            self.wished
                .wanted(|picture| self.pictures.version_of(picture))
        }

        fn next(&mut self) -> Option<Job> {
            let wanted = self.wanted();
            self.pictures.next(&wanted)
        }

        fn make(&mut self, job: &Job) {
            let (width, height) = job.size;
            let pixels = vec![0; bytes_of(job.size)];
            let pixels = ImageData::from_rgba(pixels, width, height);
            let wanted = self.wanted();
            self.pictures.take(job, Some(pixels), &wanted);
        }

        fn wish(&mut self, of: u64, picture: &Picture, side: u32) -> bool {
            let (picture, size) = (picture.clone(), (side, side));
            self.wishes.wish(of, Wish { picture, size })
        }
    }

    fn file(name: &str) -> Picture {
        Picture::Packed(name.to_owned())
    }

    /// The beginning of a file that says it is a square of this side. Nothing else
    /// of it is read here.
    fn square(side: u32) -> Option<Bytes> {
        let mut file = cover(1, [1, 2, 3], [4, 5, 6])[..33].to_vec();
        for at in [16, 20] {
            file[at..at + 4].copy_from_slice(&side.to_be_bytes());
        }
        Some(file.into())
    }

    /// One of this side has all the room there is.
    const ALL: u32 = 4096;

    #[test]
    fn what_has_no_room_is_not_made_until_it_has() {
        let mut desk = Desk::default();
        let names = ["one", "two", "three", "four", "five"].map(file);
        for (of, picture) in (0..).zip(&names) {
            desk.pictures.set(picture, square(ALL / 2));
            assert!(desk.wish(of, picture, ALL / 2));
        }
        for picture in &names[..4] {
            let job = desk.next().expect("it has room");
            assert_eq!(job.picture, *picture);
            desk.make(&job);
        }
        assert_eq!(desk.pictures.held_bytes(), MAX_PAGE_PIXEL_BYTES);
        assert!(desk.next().is_none());
        desk.pictures.set(&names[1], None);
        assert_eq!(desk.next().expect("there is room").picture, names[4]);
    }

    #[test]
    fn a_size_nobody_wishes_by_the_time_it_is_made_is_not_kept() {
        let picture = file("it");
        let mut desk = Desk::default();
        desk.pictures.set(&picture, square(20));
        assert!(desk.wish(1, &picture, 10));
        let job = desk.next().expect("one to make");
        assert!(desk.wish(1, &picture, 12));
        desk.make(&job);
        assert_eq!(desk.pictures.held_bytes(), 0);
        assert_eq!(desk.next().expect("the other").size, (12, 12));
    }

    #[test]
    fn what_takes_the_place_of_another_one_has_its_room() {
        let picture = file("it");
        let mut desk = Desk::default();
        desk.pictures.set(&picture, square(ALL));
        assert!(desk.wish(1, &picture, ALL));
        let job = desk.next().expect("it has room");
        desk.make(&job);
        assert_eq!(desk.pictures.held_bytes(), MAX_PAGE_PIXEL_BYTES);

        // Another file for the same place.
        let _ = desk.pictures.changes();
        let file = [&square(ALL).expect("a file")[..], &[0]].concat();
        desk.pictures.set(&picture, Some(file.into()));
        let job = desk.next().expect("the old one goes");
        desk.make(&job);
        assert_eq!(desk.pictures.changes().len(), 1);
        assert_eq!(desk.pictures.held_bytes(), MAX_PAGE_PIXEL_BYTES);

        // A smaller one, but before it is made the larger is shown again.
        assert!(desk.wish(1, &picture, 20));
        let job = desk.next().expect("the large one goes");
        assert_eq!(job.size, (20, 20));
        assert!(desk.wish(2, &picture, ALL));
        desk.make(&job);
        assert_eq!(desk.pictures.held_bytes(), MAX_PAGE_PIXEL_BYTES);
        assert!(desk.next().is_none());
    }

    #[test]
    fn of_fifty_sizes_the_four_largest_are_made_and_the_others_drawn_from_them() {
        let picture = file("it.png");
        let mut desk = Desk::default();
        (desk.pictures).set(&picture, Some(cover(200, [1, 2, 3], [4, 5, 6])));
        for side in 1..=50 {
            assert!(desk.wish(u64::from(side), &picture, side));
        }
        let mut made = Vec::new();
        while let Some(job) = desk.next() {
            desk.make(&job);
            made.push(job.size.0);
            assert!(made.len() < 50, "it does not end");
        }
        assert_eq!(made, [50, 49, 48, 47]);
        let Pixels::Here(small) = desk.pictures.pixels(&picture, Some((1, 1))) else {
            panic!("it is there in a larger size");
        };
        assert_eq!(small.width(), 47);
    }

    #[test]
    fn they_are_made_in_the_order_in_which_what_shows_them_came() {
        let mut desk = Desk::default();
        let names = ["one", "two", "three", "four"].map(file);
        for picture in &names {
            (desk.pictures).set(picture, Some(cover(20, [1, 2, 3], [4, 5, 6])));
        }
        // The thread hears of them in another order.
        assert!(desk.wish(3, &names[2], 10));
        desk.wanted();
        assert!(desk.wish(1, &names[0], 10));
        assert!(desk.wish(4, &names[3], 10));
        assert!(desk.wish(2, &names[1], 10));
        // One that is taken back before it was looked at is not made.
        assert!(desk.wishes.wish_none(4));
        let made = std::iter::from_fn(|| {
            let job = desk.next()?;
            desk.make(&job);
            Some(job.picture)
        });
        assert_eq!(made.take(9).collect::<Vec<_>>(), names[..3]);
    }

    #[test]
    fn what_is_taken_back_or_another_file_meanwhile_is_not_taken() {
        let picture = file("it");
        let mut desk = Desk::default();
        let side = |side| Some(cover(side, [1, 2, 3], [4, 5, 6]));
        desk.pictures.set(&picture, side(20));
        assert!(desk.wish(1, &picture, 10));
        let job = desk.next().expect("one to make");
        assert!(desk.wishes.wish_none(1));
        desk.make(&job);
        assert_eq!(desk.pictures.held_bytes(), 0);
        assert!(desk.next().is_none());

        // The file is another one after the thread looked.
        assert!(desk.wish(1, &picture, 10));
        let before = desk.wanted();
        desk.pictures.set(&picture, side(30));
        assert!(desk.pictures.next(&before).is_none());
        let job = desk.next().expect("the new one");
        desk.pictures.take(&job, None, &before);
        assert!(matches!(
            desk.pictures.pixels(&picture, None),
            Pixels::Nothing
        ));
    }
}
