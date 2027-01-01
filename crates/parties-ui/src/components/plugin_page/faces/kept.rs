//! Which pictures of members the pages of a window keep, and who shows them.
//!
//! A picture is decoded once for as long as something shows it in that size, and
//! what shows the same one in the same size shares it. All of them together take
//! [`MAX_FACE_BYTES`]. Whoever asked first has room first. What finds none stands
//! in a line, and the first of it that fits takes what gets free: so what has
//! room is the same for as long as nothing else is asked for, and no picture
//! takes the place of another one that is shown.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, Weak},
};

use lurq::images::{ImageData, ImageKey, ImageSizeCap, decoded_images};

use super::{Board, Face};

/// What the pictures of members take at most that all pages of a window keep
/// (`docs/architecture/21-plugins.md` section 5.7): 455 of the largest, which are
/// drawn wider than 64 pixels, 1,024 of at most 64, and as many of at most 36 as
/// a page and a half can have.
const MAX_FACE_BYTES: usize = 64 * 1024 * 1024;

/// One picture in one size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Asked {
    /// The key of the picture.
    pub picture: u64,
    /// Of the square it is decoded to fit in.
    pub side: u32,
}

/// A node, by the number of its board and its key.
type Owner = (u64, Arc<str>);

/// See the module.
#[derive(Default)]
pub(super) struct Kept {
    pictures: HashMap<Asked, One>,
    boards: HashMap<u64, OfBoard>,
    /// Counts the pictures that were asked for.
    count: u64,
    /// Those without room, by their sides and then by their numbers.
    line: HashMap<u32, BTreeMap<u64, Asked>>,
    /// Those that have room and are to be decoded, by their numbers.
    jobs: BTreeMap<u64, Asked>,
    bytes: usize,
    decoded: u64,
    /// It waits for a thread that decodes.
    pub is_in_line: bool,
}

struct OfBoard {
    board: Weak<Board>,
    /// What its nodes show.
    nodes: HashMap<Arc<str>, Asked>,
}

struct One {
    file: Arc<[u8]>,
    shown_by: HashSet<Owner>,
    /// How many had been asked for when it was.
    number: u64,
    is: Is,
}

enum Is {
    /// It has no room.
    Waiting,
    /// It has room and no pixels. What had none before is drawn as it was until
    /// they come.
    Coming {
        has_waited: bool,
    },
    Here(ImageData),
    /// It cannot be read, and has no room.
    Broken,
}

/// One to decode.
pub(super) struct Job {
    pub asked: Asked,
    pub file: Arc<[u8]>,
}

impl Kept {
    /// A node shows this from now on, and nothing it showed before.
    pub fn shows(
        &mut self,
        board: &Arc<Board>,
        node: &Arc<str>,
        asked: Asked,
        file: &Arc<[u8]>,
    ) -> Face {
        let of_board = self.boards.entry(board.number).or_insert_with(|| OfBoard {
            board: Arc::downgrade(board),
            nodes: HashMap::new(),
        });
        let had = of_board.nodes.insert(Arc::clone(node), asked);
        if had == Some(asked) {
            return self.face_of(asked);
        }
        let owner = (board.number, Arc::clone(node));
        let is_new = !self.pictures.contains_key(&asked);
        if is_new {
            self.stands_in_line(asked, file);
        }
        if let Some(one) = self.pictures.get_mut(&asked) {
            one.shown_by.insert(owner.clone());
        }
        if let Some(had) = had {
            self.is_shown_no_more(&owner, had);
        }
        self.gives_room();
        if is_new {
            self.begins(asked);
        }
        self.face_of(asked)
    }

    /// The node shows none any more.
    pub fn shows_none(&mut self, board: u64, node: &str) {
        let of_board = self.boards.get_mut(&board);
        let had = of_board.and_then(|of_board| of_board.nodes.remove_entry(node));
        if let Some((node, asked)) = had {
            self.is_shown_no_more(&(board, node), asked);
            self.gives_room();
        }
    }

    /// The nodes of this board of which this does not hold show none any more.
    pub fn keep(&mut self, board: u64, is_there: impl Fn(&str) -> bool) {
        let Some(of_board) = self.boards.get_mut(&board) else {
            return;
        };
        let gone = of_board.nodes.extract_if(|node, _| !is_there(node));
        let gone: Vec<_> = gone.collect();
        if of_board.nodes.is_empty() {
            self.boards.remove(&board);
        }
        for (node, asked) in gone {
            self.is_shown_no_more(&(board, node), asked);
        }
        self.gives_room();
    }

    pub fn has_jobs(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// The next one to decode.
    pub fn next(&mut self) -> Option<Job> {
        let (_, asked) = self.jobs.pop_first()?;
        let file = Arc::clone(&self.pictures.get(&asked)?.file);
        self.decoded += 1;
        Some(Job { asked, file })
    }

    /// What became of one: `None` when it cannot be read. It answers with what
    /// shows it and is to be drawn anew. What nothing shows any more is not kept.
    pub fn came(
        &mut self,
        asked: Asked,
        pixels: Option<ImageData>,
    ) -> Vec<(Arc<Board>, Vec<Arc<str>>)> {
        let Some(one) = self.pictures.get_mut(&asked) else {
            return Vec::new();
        };
        if !matches!(one.is, Is::Coming { .. }) {
            return Vec::new();
        }
        // It may have been asked for again while it was decoded.
        self.jobs.remove(&one.number);
        let is_broken = pixels.is_none();
        one.is = pixels.map_or(Is::Broken, Is::Here);
        let mut drawn: HashMap<u64, Vec<Arc<str>>> = HashMap::new();
        for (board, node) in &one.shown_by {
            drawn.entry(*board).or_default().push(Arc::clone(node));
        }
        if is_broken {
            self.bytes -= asked.bytes();
            self.gives_room();
        }
        let of_boards = drawn.into_iter().filter_map(|(board, nodes)| {
            let board = self.boards.get(&board)?.board.upgrade()?;
            Some((board, nodes))
        });
        of_boards.collect()
    }

    /// What they take, or are going to.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// How many were decoded, each time anew.
    pub fn decoded(&self) -> u64 {
        self.decoded
    }

    fn face_of(&self, asked: Asked) -> Face {
        match self.pictures.get(&asked).map(|one| &one.is) {
            Some(Is::Here(pixels)) => Face::Here(pixels.clone()),
            Some(Is::Coming { has_waited: false }) => Face::Later,
            _ => Face::Letters,
        }
    }

    fn stands_in_line(&mut self, asked: Asked, file: &Arc<[u8]>) {
        self.count += 1;
        let one = One {
            file: Arc::clone(file),
            shown_by: HashSet::new(),
            number: self.count,
            is: Is::Waiting,
        };
        self.pictures.insert(asked, one);
        let line = self.line.entry(asked.side).or_default();
        line.insert(self.count, asked);
    }

    /// The first of the line has what is free, among those that fit.
    fn gives_room(&mut self) {
        loop {
            let has_room = |side: &u32| self.bytes + bytes_of(*side) <= MAX_FACE_BYTES;
            let lines = self.line.iter().filter(|(side, _)| has_room(side));
            let firsts = lines.filter_map(|(_, line)| line.first_key_value());
            let Some((&number, &asked)) = firsts.min_by_key(|(number, _)| **number) else {
                return;
            };
            self.leaves_line(number, asked);
            self.jobs.insert(number, asked);
            self.bytes += asked.bytes();
            if let Some(one) = self.pictures.get_mut(&asked) {
                one.is = Is::Coming { has_waited: true };
            }
        }
    }

    fn leaves_line(&mut self, number: u64, asked: Asked) {
        if let Some(line) = self.line.get_mut(&asked.side) {
            line.remove(&number);
        }
    }

    /// Nothing was drawn for it yet. If it has room, it may be there already.
    fn begins(&mut self, asked: Asked) {
        let one = self.pictures.get_mut(&asked);
        let Some(one) = one.filter(|one| matches!(one.is, Is::Coming { .. })) else {
            return;
        };
        one.is = match in_the_window(asked) {
            Some(pixels) => {
                self.jobs.remove(&one.number);
                Is::Here(pixels)
            }
            None => Is::Coming { has_waited: false },
        };
    }

    fn is_shown_no_more(&mut self, owner: &Owner, asked: Asked) {
        let Some(one) = self.pictures.get_mut(&asked) else {
            return;
        };
        one.shown_by.remove(owner);
        if !one.shown_by.is_empty() {
            return;
        }
        let number = one.number;
        let had_room = matches!(one.is, Is::Coming { .. } | Is::Here(_));
        self.pictures.remove(&asked);
        self.leaves_line(number, asked);
        self.jobs.remove(&number);
        if had_room {
            self.bytes -= asked.bytes();
        }
    }
}

impl Asked {
    /// The most it takes: one that is smaller than its square counts as much.
    fn bytes(self) -> usize {
        bytes_of(self.side)
    }
}

/// Four for each pixel.
fn bytes_of(side: u32) -> usize {
    4 * side as usize * side as usize
}

/// The pixels the rest of the window has of it, if it has any.
fn in_the_window(asked: Asked) -> Option<ImageData> {
    let cap = ImageSizeCap::new(asked.side, asked.side);
    let state = decoded_images().state(ImageKey::new(asked.picture), Some(cap))?;
    state.ready().cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::plugin_page::board::PageBoard;

    const LARGE: u32 = 192;
    const SMALL: u32 = 48;
    /// So many of the large ones have room.
    const FIT: u64 = 455;

    /// What the pages of a window keep, without threads that decode.
    struct Window {
        kept: Kept,
        pages: [PageBoard; 2],
    }

    /// What is drawn for a node.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Drawn {
        Nothing,
        Picture,
        Letters,
    }

    impl Window {
        fn new() -> Self {
            Self {
                kept: Kept::default(),
                pages: [(); 2].map(|()| PageBoard::alone(|_| {})),
            }
        }

        fn shows(&mut self, page: usize, node: &str, picture: u64, side: u32) -> Drawn {
            let asked = Asked { picture, side };
            let (board, file) = (self.pages[page].board(), Arc::from([]));
            match self.kept.shows(board, &node.into(), asked, &file) {
                Face::Later => Drawn::Nothing,
                Face::Here(_) => Drawn::Picture,
                Face::Letters => Drawn::Letters,
            }
        }

        /// Node `at` of a page shows picture `at`, each in the large size.
        fn shows_all(&mut self, page: usize, pictures: std::ops::Range<u64>) -> Vec<Drawn> {
            let drawn = pictures.map(|at| self.shows(page, &at.to_string(), at, LARGE));
            drawn.collect()
        }

        fn keep(&mut self, page: usize, is_there: impl Fn(&str) -> bool) {
            self.kept.keep(self.pages[page].board().number, is_there);
        }

        fn shows_none(&mut self, page: usize, node: &str) {
            self.kept.shows_none(self.pages[page].board().number, node);
        }

        /// The pictures that are decoded until none is left, in their order.
        fn decodes(&mut self) -> Vec<u64> {
            let decoded = std::iter::from_fn(|| {
                let asked = self.kept.next()?.asked;
                self.comes(asked, true);
                Some(asked.picture)
            });
            decoded.collect()
        }

        /// The nodes that are drawn for it, by the places of their pages.
        fn comes(&mut self, asked: Asked, is_picture: bool) -> Vec<(usize, String)> {
            let pixels = is_picture.then(|| ImageData::from_rgba(vec![0; 4], 1, 1));
            let drawn = self.kept.came(asked, pixels);
            let place = |board: &Arc<Board>| {
                let mut pages = self.pages.iter();
                pages.position(|page| Arc::ptr_eq(page.board(), board))
            };
            let drawn = drawn.iter().flat_map(|(board, nodes)| {
                let page = place(board).expect("a page of this window");
                nodes.iter().map(move |node| (page, node.to_string()))
            });
            let mut drawn: Vec<_> = drawn.collect();
            drawn.sort_unstable();
            drawn
        }
    }

    #[test]
    fn what_finds_no_room_on_all_pages_together_is_letters_and_stays_so() {
        let mut window = Window::new();
        assert_eq!(window.shows_all(0, 0..300), [Drawn::Nothing; 300]);
        let of_the_other = window.shows_all(1, 300..FIT + 5);
        let (first, last) = of_the_other.split_at(155);
        assert_eq!(first, [Drawn::Nothing; 155]);
        assert_eq!(last, [Drawn::Letters; 5]);
        assert_eq!(window.decodes(), (0..FIT).collect::<Vec<_>>());
        for _ in 0..3 {
            assert_eq!(window.shows_all(0, 0..300), [Drawn::Picture; 300]);
            let of_the_other = window.shows_all(1, 300..FIT + 5);
            assert_eq!(of_the_other[..155], [Drawn::Picture; 155]);
            assert_eq!(of_the_other[155..], [Drawn::Letters; 5]);
            assert!(!window.kept.has_jobs());
        }
        assert!(window.kept.bytes() <= MAX_FACE_BYTES);
        assert_eq!(window.kept.decoded(), FIT);
    }

    #[test]
    fn what_gets_free_is_taken_by_the_first_of_the_line_that_fits() {
        let mut window = Window::new();
        window.shows_all(0, 0..FIT + 3);
        window.decodes();
        // There is still room for this one, though it asked last.
        assert_eq!(window.shows(1, "small", 900, SMALL), Drawn::Nothing);
        assert_eq!(window.decodes(), [900]);

        // One that is gone with its node, with its page, for another picture and
        // for none.
        window.keep(0, |node| node != "7");
        assert_eq!(window.decodes(), [FIT]);
        window.shows(1, "of the other page", 8, LARGE);
        window.shows_none(0, "8");
        assert_eq!(window.decodes(), [0; 0], "the other page shows it");
        window.keep(1, |_| false);
        assert_eq!(window.decodes(), [FIT + 1]);
        assert_eq!(window.shows(0, "9", 901, LARGE), Drawn::Letters);
        assert_eq!(window.decodes(), [FIT + 2]);
        window.shows_none(0, "10");
        assert_eq!(window.decodes(), [901]);

        window.keep(0, |_| false);
        assert_eq!(window.kept.bytes(), 0);
        assert!(window.kept.pictures.is_empty() && window.kept.boards.is_empty());
    }

    #[test]
    fn of_two_that_fit_the_one_that_waited_longer_has_the_room() {
        for sides in [[LARGE, SMALL], [SMALL, LARGE]] {
            let mut window = Window::new();
            window.shows_all(0, 0..FIT);
            // No other one fits after this.
            window.shows(1, "small", 900, SMALL);
            window.decodes();
            for (picture, side) in (901..).zip(sides) {
                let drawn = window.shows(1, &picture.to_string(), picture, side);
                assert_eq!(drawn, Drawn::Letters);
            }
            // Either has room now, but not both.
            window.shows_none(0, "0");
            assert_eq!(window.decodes(), [901], "{sides:?}");
        }
    }

    #[test]
    fn the_letters_stand_until_the_pixels_are_there() {
        let mut window = Window::new();
        window.shows_all(0, 0..FIT + 1);
        window.decodes();
        let last = FIT.to_string();
        window.shows_none(0, "0");
        assert_eq!(window.shows(0, &last, FIT, LARGE), Drawn::Letters);
        let asked = window.kept.next().expect("it has room").asked;
        assert_eq!(window.shows(0, &last, FIT, LARGE), Drawn::Letters);
        assert_eq!(window.comes(asked, true), [(0, last.clone())]);
        assert_eq!(window.shows(0, &last, FIT, LARGE), Drawn::Picture);
    }

    #[test]
    fn what_shows_the_same_in_the_same_size_shares_it_and_hears_of_it_alone() {
        let mut window = Window::new();
        for (page, node, picture, side) in [
            (0, "one", 1, LARGE),
            (0, "two", 1, LARGE),
            (1, "three", 1, LARGE),
            (1, "small", 1, SMALL),
            (0, "another", 2, LARGE),
        ] {
            window.shows(page, node, picture, side);
        }
        assert_eq!(window.kept.bytes(), 2 * bytes_of(LARGE) + bytes_of(SMALL));
        let asked = window.kept.next().expect("the first").asked;
        let nodes = [(0, "one"), (0, "two"), (1, "three")];
        let nodes = nodes.map(|(page, node)| (page, node.to_owned()));
        assert_eq!(window.comes(asked, true), nodes);
        assert_eq!(window.decodes(), [1, 2]);
    }

    #[test]
    fn what_cannot_be_read_gives_its_room_back_and_is_not_tried_again() {
        let mut window = Window::new();
        window.shows_all(0, 0..FIT + 1);
        let asked = window.kept.next().expect("the first").asked;
        assert_eq!(window.comes(asked, false), [(0, "0".to_owned())]);
        assert_eq!(window.decodes(), (1..=FIT).collect::<Vec<_>>());
        assert_eq!(window.shows(0, "0", 0, LARGE), Drawn::Letters);
        assert!(!window.kept.has_jobs());
        let bytes = window.kept.bytes();
        window.shows_none(0, "0");
        assert_eq!(window.kept.bytes(), bytes);
    }

    #[test]
    fn what_nothing_shows_any_more_is_not_decoded_and_not_kept() {
        let mut window = Window::new();
        window.shows_all(0, 0..2);
        let asked = window.kept.next().expect("the first").asked;
        window.keep(0, |_| false);
        assert!(!window.kept.has_jobs());
        assert!(window.comes(asked, true).is_empty());
        assert_eq!(window.kept.bytes(), 0);

        // It is shown again before the thread is done with it: that is enough.
        window.shows_all(0, 0..1);
        let asked = window.kept.next().expect("the first").asked;
        window.keep(0, |_| false);
        window.shows_all(0, 0..1);
        assert_eq!(window.comes(asked, true), [(0, "0".to_owned())]);
        assert!(!window.kept.has_jobs());
        assert_eq!(window.kept.bytes(), bytes_of(LARGE));
    }
}
