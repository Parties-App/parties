//! The pictures of a page: their files, and what was made of them to be drawn.
//!
//! A picture is decoded away from the window's thread ([`decoding`]) to the
//! size it is shown at in pixels of the screen, and no larger than it is. All
//! that was made for a page has [`MAX_PAGE_PIXEL_BYTES`]; what finds no room
//! there stays a grey field, and is tried again whenever there is more. A file
//! that takes the place of another one is drawn once it is decoded, and until
//! then the old one stands. What the page does not name any more goes at once.

pub(super) mod decoding;

use std::collections::{BTreeMap, HashMap, HashSet};

use lurq::images::ImageData;
use parties_plugin_api::page::{Names, Picture};
use parties_proto::bytes::Bytes;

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

/// Something shows this picture so large.
pub(super) struct Wish {
    /// Whose wish it is. It has one, the last.
    pub of: u64,
    pub picture: Picture,
    pub size: PixelSize,
}

/// See the module.
#[derive(Default)]
pub(super) struct Pictures {
    files: HashMap<Picture, File>,
    /// In the order in which what shows them came: the first ones find room.
    wishes: BTreeMap<u64, Wish>,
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

    /// Whether the wish is another one than there was.
    pub fn wish(&mut self, wish: Wish) -> bool {
        let had = self.wishes.get(&wish.of);
        if had.is_some_and(|had| had.size == wish.size && had.picture == wish.picture) {
            return false;
        }
        self.wishes.insert(wish.of, wish);
        true
    }

    /// Whether there was one.
    pub fn wish_none(&mut self, of: u64) -> bool {
        self.wishes.remove(&of).is_some()
    }

    pub fn size_of(&self, picture: &Picture) -> Option<PixelSize> {
        self.files.get(picture)?.size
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
    /// next: what is wished, is not there and has room.
    pub fn next(&mut self) -> Option<Job> {
        let wanted = self.wanted();
        for (picture, sizes) in &wanted {
            if let Some(file) = self.files.get_mut(picture) {
                file.let_go_of_others(sizes);
            }
        }
        wanted.iter().find_map(|(picture, sizes)| {
            let file = self.files.get(picture)?;
            let is_made = |size| (file.made.iter()).any(|made| made.is(file.version, size));
            let held = self.held_without(picture, sizes);
            let has_room = |size| held + bytes_of(size) <= MAX_PAGE_PIXEL_BYTES;
            let size = (sizes.iter()).find(|size| !is_made(**size) && has_room(**size))?;
            Some(Job {
                picture: picture.clone(),
                bytes: file.bytes.clone(),
                size: *size,
                version: file.version,
            })
        })
    }

    /// Every picture that is shown and can be read, in the order in which the
    /// first of what shows it came, with its sizes. Two thousand nodes may show
    /// the same one, so this goes through the wishes once and not for each.
    fn wanted(&self) -> Vec<(Picture, Vec<PixelSize>)> {
        let mut places: HashMap<&Picture, usize> = HashMap::new();
        let mut wanted: Vec<(Picture, Vec<PixelSize>)> = Vec::new();
        for wish in self.wishes.values() {
            let file = self.files.get(&wish.picture);
            let Some(of_file) = file.and_then(|file| file.size) else {
                continue;
            };
            let place = *places.entry(&wish.picture).or_insert_with(|| {
                wanted.push((wish.picture.clone(), Vec::new()));
                wanted.len() - 1
            });
            wanted[place].1.push(covering(of_file, wish.size));
        }
        for (_, sizes) in &mut wanted {
            in_order(sizes);
        }
        wanted
    }

    /// Takes what became of `job`, if that is of use: the file may have changed
    /// meanwhile, and so may what is wished.
    pub fn take(&mut self, job: &Job, pixels: Option<ImageData>) {
        let Some(file) = self
            .files
            .get(&job.picture)
            .filter(|file| file.version == job.version)
        else {
            return;
        };
        let Some(pixels) = pixels else {
            return self.is_no_picture(&job.picture);
        };
        let sizes = self.sizes(&job.picture, file).unwrap_or_default();
        let held = self.held_without(&job.picture, &sizes);
        if !sizes.contains(&job.size) || held + bytes_of(job.size) > MAX_PAGE_PIXEL_BYTES {
            return;
        }
        let Some(file) = self.files.get_mut(&job.picture) else {
            return;
        };
        file.made.retain(|made| made.is_one_of(job.version, &sizes));
        file.made.push(Made {
            version: job.version,
            pixels,
        });
        self.changed.insert(job.picture.clone());
    }

    fn is_no_picture(&mut self, picture: &Picture) {
        if let Some(file) = self.files.get_mut(picture) {
            file.size = None;
            file.made.clear();
            self.changed.insert(picture.clone());
        }
    }

    /// The sizes a picture is made in.
    fn sizes(&self, picture: &Picture, file: &File) -> Option<Vec<PixelSize>> {
        let of_file = file.size?;
        let wishes = self.wishes.values().filter(|wish| wish.picture == *picture);
        let mut sizes: Vec<_> = wishes.map(|wish| covering(of_file, wish.size)).collect();
        in_order(&mut sizes);
        Some(sizes)
    }

    /// What all pixels take but those of `picture` that go when new ones of it
    /// come: of a file before this one, and of sizes nobody wishes any more.
    fn held_without(&self, picture: &Picture, sizes: &[PixelSize]) -> usize {
        let stays = |of: &Picture, file: &File, made: &Made| {
            of != picture || made.is_one_of(file.version, sizes)
        };
        let made = (self.files.iter())
            .flat_map(|(of, file)| (file.made.iter()).filter(move |made| stays(of, file, made)));
        made.map(Made::bytes).sum()
    }

    pub fn held_bytes(&self) -> usize {
        let made = self.files.values().flat_map(|file| &file.made);
        made.map(Made::bytes).sum()
    }
}

impl File {
    /// Once it is there in all of `sizes`, no other one is of use.
    fn let_go_of_others(&mut self, sizes: &[PixelSize]) {
        let is_made = |size: &PixelSize| self.made.iter().any(|made| made.is(self.version, *size));
        if sizes.iter().all(is_made) {
            let version = self.version;
            self.made.retain(|made| made.is_one_of(version, sizes));
        }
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
    use super::*;
    use crate::fixtures::plugin_pages::cover;

    #[test]
    fn of_fifty_sizes_the_four_largest_are_made_and_the_others_drawn_from_them() {
        let picture = Picture::Packed("it.png".to_owned());
        let mut pictures = Pictures::default();
        pictures.set(&picture, Some(cover(200, [1, 2, 3], [4, 5, 6])));
        for side in 1..=50 {
            let size = (side, side);
            let picture = picture.clone();
            let of = u64::from(side);
            assert!(pictures.wish(Wish { of, picture, size }));
        }
        let mut made = Vec::new();
        while let Some(job) = pictures.next() {
            let (width, height) = job.size;
            let pixels = vec![0; bytes_of(job.size)];
            pictures.take(&job, Some(ImageData::from_rgba(pixels, width, height)));
            made.push(width);
            assert!(made.len() < 50, "it does not end");
        }
        assert_eq!(made, [50, 49, 48, 47]);
        let Pixels::Here(small) = pictures.pixels(&picture, Some((1, 1))) else {
            panic!("it is there in a larger size");
        };
        assert_eq!(small.width(), 47);
    }
}
