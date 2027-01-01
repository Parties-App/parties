//! The pictures of members on the pages of a window.
//!
//! They are the client's own. But nowhere else there can be two thousand, and
//! so they are drawn otherwise. The toolkit has a component that waits for the
//! pixels of a picture and is drawn anew by itself when they come, which costs
//! more than all the rest of a page and is in no turn of it. Here the page waits
//! for all of them, and draws those that came in its turns.
//!
//! Nor are they decoded where the toolkit decodes the other pictures of the
//! window. It keeps those that were asked for last, and a page would push out
//! all others, and its own as well before they are drawn. The pages have a room
//! for themselves ([`kept`]) and threads for themselves. What the toolkit has of
//! a picture already they take, and they put nothing there.

mod kept;

use std::{
    sync::{
        Arc, Mutex, OnceLock, Weak,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use lurq::images::{ImageData, ImageSizeCap, ImageSource, decode_image};

use self::kept::{Asked, Job, Kept};
use super::{
    board::{Board, locked},
    pictures::decoding::survived,
};
use crate::{components::avatar::decode_size, model::Picture};

/// How many pictures of members are decoded at once, for all pages of the client.
const DECODERS: usize = 2;

/// What there is to draw of the picture of a member.
pub(super) enum Face {
    /// It is being decoded: its place is empty.
    Later,
    Here(ImageData),
    /// It cannot be read, or has no room: the letters of the name are drawn.
    Letters,
}

/// What the pages that take turns with each other keep of the pictures of members.
/// Every copy is the same.
#[derive(Clone, Default)]
pub(super) struct Faces(Arc<Mutex<Kept>>);

impl Faces {
    /// Lets go of what these nodes of a board showed of which this does not hold.
    pub fn keep(&self, board: u64, is_there: impl Fn(&str) -> bool) {
        self.changes(|kept| kept.keep(board, is_there));
    }

    /// What they take now, and how often one was decoded so far.
    pub fn bytes_and_decoded(&self) -> (usize, u64) {
        let kept = locked(&self.0);
        (kept.bytes(), kept.decoded())
    }

    /// Whatever changes may give room to something that waits for it, and that is
    /// to be decoded then.
    fn changes<T>(&self, change: impl FnOnce(&mut Kept) -> T) -> T {
        let mut kept = locked(&self.0);
        let changed = change(&mut kept);
        // It stands in the line once, and there again until all is decoded.
        if !kept.is_in_line && kept.has_jobs() {
            let line = decoders();
            kept.is_in_line = line.is_some_and(|line| line.send(Arc::downgrade(&self.0)).is_ok());
        }
        changed
    }

    /// Decodes one, and has it drawn.
    fn decodes_one(&self) {
        let job = self.changes(|kept| {
            kept.is_in_line = false;
            kept.next()
        });
        let Some(Job { asked, file }) = job else {
            return;
        };
        let cap = ImageSizeCap::new(asked.side, asked.side);
        let file = ImageSource::Bytes(file);
        let pixels = survived(|| decode_image(&file, Some(cap)).ok());
        for (board, nodes) in self.changes(|kept| kept.came(asked, pixels)) {
            board.beats.draw_next(nodes);
            board.asks_for_turn();
        }
    }
}

/// The line of the threads that decode. `None` when the system gave none: then
/// the places of the pictures stay empty.
fn decoders() -> Option<&'static Sender<Weak<Mutex<Kept>>>> {
    static LINE: OnceLock<Option<Sender<Weak<Mutex<Kept>>>>> = OnceLock::new();
    let line = LINE.get_or_init(|| {
        let (line, all) = channel();
        let all = Arc::new(Mutex::new(all));
        let threads = (0..DECODERS).filter(|at| {
            let all = Arc::clone(&all);
            let thread = thread::Builder::new().name(format!("page-faces-{at}"));
            thread.spawn(move || work(&all)).is_ok()
        });
        (threads.count() > 0).then_some(line)
    });
    line.as_ref()
}

fn work(all: &Mutex<Receiver<Weak<Mutex<Kept>>>>) {
    loop {
        let next = locked(all).recv();
        let Ok(next) = next else {
            return;
        };
        if let Some(kept) = next.upgrade() {
            Faces(kept).decodes_one();
        }
    }
}

impl Board {
    /// The pixels of `picture` for a node that is `size` wide, for as long as it
    /// shows that one. While there are none the node is drawn again once they come.
    pub fn face(self: &Arc<Self>, node: &Arc<str>, picture: &Picture, size: f32) -> Face {
        let asked = Asked {
            picture: picture.key,
            side: decode_size(size),
        };
        let faces = self.turns.faces();
        faces.changes(|kept| kept.shows(self, node, asked, &picture.bytes))
    }

    /// The node shows no picture of a member, or none any more.
    pub fn no_face(&self, node: &str) {
        let faces = self.turns.faces();
        faces.changes(|kept| kept.shows_none(self.number, node));
    }
}
