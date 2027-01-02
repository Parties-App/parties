//! Which pictures of members the pages of a window keep, and who shows them.
//!
//! A picture is decoded once for as long as something shows it in that size, and
//! what shows the same one in the same size shares it. All of them together take
//! [`MAX_FACE_BYTES`]. Whoever asked first has room first. What finds none stands
//! in a line, and the first of it that fits takes what gets free: so what has
//! room is the same for as long as nothing else is asked for, and no picture
//! takes the place of another one that is shown.
//!
//! What a page shows is said for all of it at once ([`Kept::shows`]), as its turn
//! begins, and not by each node once that is drawn. They are drawn one after the
//! other, some of them turns later, and what one lets go of is often what the next
//! one shows: members who change places, or are the same under other keys. So
//! nothing that is on the page before and after is let go of, whatever shows it,
//! and nothing has to be held for a node that is still to be drawn.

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
    /// Those that are being decoded. There are no more of them than threads.
    decoding: HashSet<Asked>,
    bytes: usize,
    decoded: u64,
    /// It waits for a thread that decodes.
    pub is_in_line: bool,
}

struct OfBoard {
    board: Weak<Board>,
    /// What its nodes show.
    nodes: HashMap<Arc<str>, Asked>,
    /// Those that are to show one in a size that is not known yet.
    unmeasured: HashSet<Arc<str>>,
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

/// The picture of a member, as a node of a page shows it.
pub(super) struct Shows {
    pub node: Arc<str>,
    pub asked: Asked,
    pub file: Arc<[u8]>,
}

/// One to decode.
pub(super) struct Job {
    pub asked: Asked,
    pub file: Arc<[u8]>,
}

impl Kept {
    /// The board shows these from now on and nothing else, in the order in which
    /// they are to have room, and the nodes of `unmeasured` once it is known how large
    /// they are drawn. What it showed before as well stays as it is.
    pub fn shows(&mut self, board: &Arc<Board>, all: Vec<Shows>, unmeasured: HashSet<Arc<str>>) {
        let number = board.number;
        let had = self.boards.remove(&number);
        let had = had.map(|of_board| of_board.nodes).unwrap_or_default();
        let mut nodes = HashMap::with_capacity(all.len());
        let mut new = Vec::new();
        for Shows { node, asked, file } in all {
            if had.get(&node) != Some(&asked) {
                if !self.pictures.contains_key(&asked) {
                    self.stands_in_line(asked, file);
                    new.push(asked);
                }
                if let Some(one) = self.pictures.get_mut(&asked) {
                    one.shown_by.insert((number, Arc::clone(&node)));
                }
            }
            nodes.insert(node, asked);
        }
        for (node, asked) in had {
            if nodes.get(&node) != Some(&asked) {
                self.is_shown_no_more(&(number, node), asked);
            }
        }
        if !nodes.is_empty() || !unmeasured.is_empty() {
            let of_board = OfBoard {
                board: Arc::downgrade(board),
                nodes,
                unmeasured,
            };
            self.boards.insert(number, of_board);
        }
        self.gives_room();
        for asked in new {
            self.begins(asked);
        }
    }

    pub fn has_jobs(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// The next one to decode.
    pub fn next(&mut self) -> Option<Job> {
        let (_, asked) = self.jobs.pop_first()?;
        let file = Arc::clone(&self.pictures.get(&asked)?.file);
        self.decoded += 1;
        self.decoding.insert(asked);
        Some(Job { asked, file })
    }

    /// What became of one: `None` when it cannot be read. It answers with what
    /// shows it and is to be drawn anew. What nothing shows any more is not kept.
    pub fn came(
        &mut self,
        asked: Asked,
        pixels: Option<ImageData>,
    ) -> Vec<(Arc<Board>, Vec<Arc<str>>)> {
        self.decoding.remove(&asked);
        // It may be another one by now that is asked for, without room or there.
        let one = self.pictures.get_mut(&asked);
        let Some(one) = one.filter(|one| matches!(one.is, Is::Coming { .. })) else {
            return Vec::new();
        };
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

    /// What there is to draw for a node.
    pub fn face_of(&self, board: u64, node: &str) -> Face {
        let of_board = self.boards.get(&board);
        if of_board.is_some_and(|of_board| of_board.unmeasured.contains(node)) {
            return Face::Later;
        }
        let asked = of_board.and_then(|of_board| of_board.nodes.get(node));
        let one = asked.and_then(|asked| self.pictures.get(asked));
        match one.map(|one| &one.is) {
            Some(Is::Here(pixels)) => Face::Here(pixels.clone()),
            Some(Is::Coming { has_waited: false }) => Face::Later,
            _ => Face::Letters,
        }
    }

    fn stands_in_line(&mut self, asked: Asked, file: Arc<[u8]>) {
        self.count += 1;
        let one = One {
            file,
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
            // What is being decoded for somebody who let go of it is for this one.
            if !self.decoding.contains(&asked) {
                self.jobs.insert(number, asked);
            }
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
mod tests;
