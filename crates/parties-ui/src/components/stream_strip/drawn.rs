//! What the strip was drawn with last ([`Drawn`]), and what became of its
//! tiles since.

use super::super::stream_tile::{Kept, Shown, stream_id};
use crate::model::StreamName;

/// What the strip was drawn with last.
#[derive(Default)]
pub(super) struct Drawn {
    /// The streams that are watched; none before the first time.
    pub(super) watched: Vec<StreamName>,
    /// Those of them that are on the canvas.
    pub(super) on_canvas: Vec<StreamName>,
    pub(super) tiles: Vec<Placed>,
    /// The tile the keyboard was on when the strip was laid out last.
    pub(super) keyboard_on: Option<String>,
    /// The stream to whose tile the canvas passed the keyboard.
    pub(super) passed: Option<StreamName>,
}

/// A tile that is in the strip.
#[derive(Clone)]
pub(super) struct Placed {
    pub(super) id: String,
    /// The tile of a stream and its buttons.
    pub(super) kept: Kept,
    /// It came after the strip was first drawn.
    pub(super) came: bool,
    /// What the buttons of a stream were made of when they were drawn last:
    /// where it is watched, and whether others are on the canvas.
    offers: Option<(Shown, bool)>,
}

impl Drawn {
    /// Takes the tiles that are drawn now.
    pub(super) fn follow(&mut self, ids: impl Iterator<Item = String>) -> Moved {
        let first = self.watched.is_empty();
        let mut before = core::mem::take(&mut self.tiles);
        let stood: Vec<String> = before.iter().map(|tile| tile.id.clone()).collect();
        let pointed = before.iter().position(|it| it.kept.hovered.get_untracked());
        self.tiles = ids
            .map(|id| match before.iter().position(|tile| tile.id == id) {
                Some(known) => before.swap_remove(known),
                None => Placed {
                    id,
                    kept: Kept::new(),
                    came: !first,
                    offers: None,
                },
            })
            .collect();
        let stands = |at: usize| self.tiles.get(at).is_some_and(|tile| tile.id == stood[at]);
        let any = !first && (stood.len() != self.tiles.len() || !(0..stood.len()).all(stands));
        Moved {
            any,
            pointed: any && !pointed.is_some_and(stands),
            left_the_keyboard: before.iter().any(|gone| gone.kept.has_focus()),
        }
    }

    /// The buttons of the stream `name` are made of `offers` now. Returns
    /// whether they did something else, on the tile under the pointer.
    pub(super) fn offers(&mut self, name: StreamName, offers: (Shown, bool)) -> bool {
        let id = stream_id(name);
        let tile = self.tiles.iter_mut().find(|tile| tile.id == id);
        tile.is_some_and(|tile| {
            let before = tile.offers.replace(offers);
            let other = before.is_some_and(|before| before != offers);
            other && tile.kept.hovered.get_untracked()
        })
    }

    pub(super) fn tile(&self, id: &str) -> Option<&Placed> {
        self.tiles.iter().find(|tile| tile.id == id)
    }
}

/// What became of the tiles when others came or went.
pub(super) struct Moved {
    pub(super) any: bool,
    /// The one under the pointer is not where it was, or there was none.
    pub(super) pointed: bool,
    /// The keyboard was on one that is gone.
    pub(super) left_the_keyboard: bool,
}
