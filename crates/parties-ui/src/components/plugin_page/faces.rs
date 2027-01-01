//! The pictures of members on a page.
//!
//! They are the client's own, and come from where the rest of the window has
//! them: what a picture is decoded to there is not decoded again. But nowhere
//! else there can be two thousand, and so they are drawn otherwise. The toolkit
//! has a component that waits for the pixels of a picture and is drawn anew by
//! itself when they come, which costs more than all the rest of a page and is in
//! no turn of it. Here the page waits for all of them, and draws those that came
//! in its turns.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use lurq::images::{
    ImageData, ImageKey, ImageLoadState, ImageSizeCap, ImageSource, decoded_images,
};

use super::board::{Board, locked};
use crate::{components::avatar::decode_size, model::Picture};

/// What there is to draw of the picture of a member.
pub(super) enum Face {
    /// It is being decoded: its place is empty.
    Later,
    Here(ImageData),
    /// It cannot be read.
    Broken,
}

/// Which nodes were drawn without the pixels they wait for. See the module.
#[derive(Default)]
pub(super) struct Faces(Mutex<Waiting>);

#[derive(Default)]
struct Waiting {
    /// By the keys of the nodes.
    nodes: HashMap<Arc<str>, Asked>,
    /// Hears that one is decoded. It is one for the board: the toolkit tells each
    /// that was given to it once.
    hears: Option<Arc<dyn Fn() + Send + Sync>>,
}

/// One picture in one size, as the toolkit knows it.
type Asked = (ImageKey, ImageSizeCap);

impl Faces {
    /// Lets go of what is not on the page any more.
    pub fn keep(&self, is_there: impl Fn(&str) -> bool) {
        locked(&self.0).nodes.retain(|key, _| is_there(key));
    }

    /// Those whose pixels are there by now, or are never going to be.
    fn came(&self) -> Vec<Arc<str>> {
        let is_coming = |(key, cap): &Asked| {
            let state = decoded_images().state(*key, Some(*cap));
            state.is_some_and(|state| state.is_loading())
        };
        let mut waiting = locked(&self.0);
        let came = (waiting.nodes).extract_if(|_, asked| !is_coming(asked));
        came.map(|(key, _)| key).collect()
    }
}

impl Board {
    /// The pixels of `picture` for a node that is `size` wide. While there are
    /// none the node is drawn again once they come.
    pub fn face(self: &Arc<Self>, node: &Arc<str>, picture: &Picture, size: f32) -> Face {
        let side = decode_size(size);
        let (key, cap) = (ImageKey::new(picture.key), ImageSizeCap::new(side, side));
        // Held for as long as it is asked for: what comes meanwhile waits here
        // until the node is among those it was for.
        let mut waiting = locked(&self.faces.0);
        let hears = waiting.hears.get_or_insert_with(|| {
            let board = Arc::downgrade(self);
            Arc::new(move || {
                if let Some(board) = board.upgrade() {
                    board.draws_faces_that_came();
                }
            })
        });
        let file = || ImageSource::Bytes(Arc::clone(&picture.bytes));
        match decoded_images().load(key, Some(cap), file, Some(Arc::clone(hears))) {
            ImageLoadState::Loading => {
                waiting.nodes.insert(Arc::clone(node), (key, cap));
                Face::Later
            }
            ImageLoadState::Ready(pixels) => Face::Here(pixels),
            ImageLoadState::Failed(_) => Face::Broken,
        }
    }

    fn draws_faces_that_came(self: &Arc<Self>) {
        self.beats.draw_next(self.faces.came());
        self.asks_for_turn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{components::plugin_page::board::PageBoard, fixtures::plugin_pages::Thing};

    #[test]
    fn a_node_that_is_gone_waits_for_no_picture() {
        let members = |keys: &[&str]| {
            let members = keys.iter().map(|key| Thing::avatar(*key, 1, 20.0));
            Thing::row("root").holding(members).page()
        };
        let page = PageBoard::alone(|_| {});
        let board = page.board();
        page.show(&members(&["stays", "goes"]));
        board.begins_turn();
        for key in ["stays", "goes"] {
            let asked = (ImageKey::new(1), ImageSizeCap::new(48, 48));
            locked(&board.faces.0).nodes.insert(key.into(), asked);
        }
        board.ends_turn();
        page.show(&members(&["stays"]));
        board.begins_turn();
        let waiting = locked(&board.faces.0);
        assert_eq!(
            waiting.nodes.keys().map(|key| &**key).collect::<Vec<_>>(),
            ["stays"]
        );
    }
}
