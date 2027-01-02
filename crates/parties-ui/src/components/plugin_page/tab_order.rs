//! The order of Tab in a scene whose things do not lie above each other in the
//! order they have on the page.
//!
//! The toolkit goes through what it draws as it draws it, and what is above others
//! is drawn after them. So here Tab is taken from it. Before and behind all that is
//! in the scene stands something nobody sees ([`Ends`]): there the keyboard comes in
//! and is led to the first or the last thing, and from there it is let out.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::{
        ctx::{Ctx, FocusHandle},
        events::KeyboardEvent,
    },
    components::Stack,
    core::ElementRef,
    node::Element as Built,
};

use super::{board::PageBoard, focus::stops_in};

/// The two ends of a scene, for the keyboard.
#[derive(Default)]
pub(super) struct Ends {
    first: ElementRef,
    last: ElementRef,
    /// The keyboard goes out over the one it is led to.
    lets_out: AtomicBool,
}

impl Ends {
    /// `place` with these things, through which Tab goes as the page has them.
    pub fn around(
        self: &Arc<Self>,
        place: Stack,
        things: Vec<Built>,
        ctx: &Ctx,
        (board, scene): (&PageBoard, &Arc<str>),
    ) -> Stack {
        let focus = ctx.focus_handle();
        let end = |is_first: bool| {
            let (ends, focus) = (Arc::clone(self), focus.clone());
            let (board, scene) = (board.clone(), Arc::clone(scene));
            let place = if is_first { &self.first } else { &self.last };
            Stack::new()
                .ref_element(place.clone())
                .size(0.0, 0.0)
                .tab_index(0)
                .on_focus(move || ends.comes_to(is_first, &focus, (&board, &scene)))
        };
        let (ends, steps) = (Arc::clone(self), focus.clone());
        let (board, scene) = (board.clone(), Arc::clone(scene));
        place
            .child(end(true).key("first"))
            .with_children(things)
            .child(end(false).key("last"))
            .on_key_down(move |event: KeyboardEvent| {
                let is_tab = event.key == "Tab" && !event.ctrl && !event.alt && !event.meta;
                if is_tab && ends.steps(event.shift, &steps, (&board, &scene)) {
                    event.prevent_default();
                }
            })
    }

    /// From what has the keyboard to the next, or out of the scene. Whether it was on
    /// something in there.
    fn steps(
        &self,
        is_back: bool,
        focus: &FocusHandle,
        (board, scene): (&PageBoard, &str),
    ) -> bool {
        let (board, stops) = (board.board(), stops_in(&board.board().shown(), scene));
        let now = board.focus.by();
        let Some(at) = now.and_then(|now| stops.iter().position(|stop| *stop == now)) else {
            return false;
        };
        let next = if is_back {
            at.checked_sub(1)
        } else {
            Some(at + 1)
        };
        if let Some(next) = next.and_then(|next| stops.get(next)) {
            board.focus.goes(&board.shown(), next);
        } else {
            self.lets_out.store(true, Ordering::Relaxed);
            focus.focus_visible(if is_back { &self.first } else { &self.last });
        }
        true
    }

    fn comes_to(&self, is_first: bool, focus: &FocusHandle, (board, scene): (&PageBoard, &str)) {
        if self.lets_out.swap(false, Ordering::Relaxed) {
            focus.tab(is_first);
            return;
        }
        let shown = board.board().shown();
        let stops = stops_in(&shown, scene);
        let stop = if is_first {
            stops.first()
        } else {
            stops.last()
        };
        match stop {
            Some(stop) => board.board().focus.goes(&shown, stop),
            None => focus.tab(!is_first),
        }
    }
}
