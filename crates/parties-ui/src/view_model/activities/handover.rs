//! What the frame of a page leaves to the one after it when the page goes onto the
//! whole screen or comes back from there.
//!
//! The whole screen is another place in the window, so another frame is drawn there.
//! To the person it is the same page: it does not come in a second time, and the
//! keyboard is where it was.

use std::sync::Mutex;

use super::lock;
use crate::{model::PageNumber, view_model::ShellModel};

/// What of a page had the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PagePart {
    /// The bar of the frame.
    Bar,
    /// What the plugin drew, or the frame in its place.
    Content,
}

/// Where the keyboard was in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageKeyboard {
    pub on: PagePart,
    /// It was shown there: a key brought it, or was pressed since.
    pub is_visible: bool,
}

/// What a frame leaves behind.
struct Left {
    page: PageNumber,
    keyboard: Option<PageKeyboard>,
}

#[derive(Default)]
pub(super) struct Handover(Mutex<Option<Left>>);

impl ShellModel {
    fn page_handover(&self) -> &Handover {
        &self.inner.signals.activities.handover
    }

    /// This page is about to be drawn by another frame.
    pub(crate) fn page_changes_frames(&self, page: PageNumber, keyboard: Option<PageKeyboard>) {
        *lock(&self.page_handover().0) = Some(Left { page, keyboard });
    }

    /// Where the keyboard was in the frame that drew this page until now. `None` where
    /// none did.
    pub(crate) fn page_came_from_a_frame(&self, page: PageNumber) -> Option<Option<PageKeyboard>> {
        let left = lock(&self.page_handover().0).take_if(|left| left.page == page)?;
        Some(left.keyboard)
    }

    /// The window is drawn. Where no other frame came by now the page is nowhere to be
    /// seen, and the one that draws it again some time takes the keyboard from nobody.
    pub(crate) fn no_frame_comes(&self) {
        let left = lock(&self.page_handover().0).take();
        if let Some(board) = left.and_then(|left| self.page_board(left.page)) {
            board.stays_out_of_view();
        }
    }
}
