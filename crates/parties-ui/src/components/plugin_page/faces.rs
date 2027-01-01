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
use parties_plugin_api::page::Element;

use self::kept::{Asked, Job, Kept, Shows};
use super::{
    board::{Board, locked},
    node::face_size,
    pictures::decoding::survived,
    shown::Shown,
};
use crate::components::avatar::decode_size;

/// How many pictures of members are decoded at once, for all pages of the client.
const DECODERS: usize = 2;

/// What there is to draw of the picture of a member.
pub(super) enum Face {
    /// It is being decoded: its place is empty.
    Later,
    Here(ImageData),
    /// There is none, it cannot be read, or it has no room: the letters of the name
    /// are drawn.
    Letters,
}

/// What the pages that take turns with each other keep of the pictures of members.
/// Every copy is the same.
#[derive(Clone, Default)]
pub(super) struct Faces(Arc<Mutex<Kept>>);

impl Faces {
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

/// How large each node is drawn, as far as a picture is made for that. `None` for
/// what lies in a scene of which that is not known yet.
fn zooms(shown: &Shown, board: &Board) -> Vec<Option<f32>> {
    let nodes = shown.page.nodes();
    let mut all = vec![Some(1.0); nodes.len()];
    // What holds something comes before it.
    for (at, node) in (0..).zip(nodes) {
        let own = all[at as usize];
        let is_scene = matches!(node.element, Element::Scene(_));
        let scene = is_scene.then(|| {
            let key = shown.key_at(at)?;
            Some(board.flights.zoom_of(&key)?.most)
        });
        let zoom = scene.unwrap_or(own);
        for child in &node.children {
            let place = nodes[*child as usize].style.place.filter(|_| is_scene);
            let scale = place.map_or(1.0, |place| place.scale);
            all[*child as usize] = zoom.map(|zoom| zoom * scale);
        }
    }
    all
}

impl Board {
    /// The window draws this page from now on, in this turn and in some after it:
    /// so its members, and no others, are what the board shows.
    pub fn shows_faces_of(self: &Arc<Self>, shown: &Shown) {
        let nodes = (0..).zip(shown.page.nodes()).zip(zooms(shown, self));
        let faces = nodes.filter_map(|((index, node), zoom)| {
            let Element::Avatar(member) = node.element else {
                return None;
            };
            let picture = shown.people.get(&member)?.avatar.picture.as_ref()?;
            Some(Shows {
                node: shown.key_at(index)?,
                asked: Asked {
                    picture: picture.key,
                    side: decode_size(face_size(node) * zoom?),
                },
                file: Arc::clone(&picture.bytes),
            })
        });
        self.shows_these(faces.collect());
    }

    /// The board is not drawn any more.
    pub fn shows_no_faces(self: &Arc<Self>) {
        self.shows_these(Vec::new());
    }

    fn shows_these(self: &Arc<Self>, faces: Vec<Shows>) {
        let all = self.turns.faces();
        all.changes(|kept| kept.shows(self, faces));
    }

    /// What there is to draw for the node of a member. While it is not there yet
    /// the node is drawn again once it comes.
    pub fn face(&self, node: &str) -> Face {
        locked(&self.turns.faces().0).face_of(self.number, node)
    }
}
