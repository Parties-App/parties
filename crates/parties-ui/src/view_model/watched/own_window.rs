//! The window of one stream, as itself: whether it closes, and how what is
//! pressed in it goes through the guard of all the windows
//! ([`super::presses`]).

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use lurq::app::{
    events::{KeyboardEvent, MouseEvent},
    window::WindowHandle,
};

use super::{
    pointer::Pointer,
    presses::{InWindow, Leads, Presses},
};
use crate::{
    commands::Command,
    model::{ScaledPlace, StreamName, Watching},
    view_model::ShellModel,
};

/// The window of a stream. It shows that one for as long as the state has it
/// apart, and no other one ever.
#[derive(Clone)]
pub(crate) struct OwnWindow {
    model: ShellModel,
    stream: StreamName,
    window: WindowHandle,
    /// It closes: a stream that is put out again gets another window.
    closes: Arc<AtomicBool>,
    had_keyboard: Arc<AtomicBool>,
    pointer: Arc<Pointer>,
}

impl OwnWindow {
    pub(crate) fn new(model: ShellModel, stream: StreamName, window: WindowHandle) -> Self {
        Self {
            model,
            stream,
            window,
            closes: Arc::default(),
            had_keyboard: Arc::default(),
            pointer: Arc::new(Pointer::new()),
        }
    }

    fn presses(&self) -> &Presses {
        &self.model.inner.watched.presses
    }

    pub(crate) const fn name(&self) -> InWindow {
        InWindow::OfStream(self.stream)
    }

    /// Closes it once the stream of `watching` is not in a window of its own any
    /// more. It is the one place that closes it, and it may be called from any
    /// thread: a window that is minimised is not drawn, and closes all the same.
    pub(crate) fn follow(&self, watching: &Watching) {
        let view = watching.get(self.stream);
        let stays = view.is_some_and(|view| view.popped_out);
        if !stays && !self.closes.swap(true, Ordering::AcqRel) {
            self.window.close();
            self.presses().is_gone(self.name());
            self.model.own_window_closes(self.stream);
        }
    }

    pub(crate) fn closes(&self) -> bool {
        self.closes.load(Ordering::Acquire)
    }

    /// It is at `place` now.
    pub(crate) fn is_at(&self, place: ScaledPlace) {
        if !self.closes() {
            self.model.own_window_is_at(self.stream, place);
        }
    }

    /// The answer to a press of a button here, each of which changes what is
    /// watched: sends `command` for one that counts. What has the keyboard in
    /// the main window keeps it, unlike after [`ShellModel::command`].
    pub(crate) fn changes_watching(
        &self,
        command: Command,
    ) -> impl Fn(MouseEvent) + Send + Sync + use<> {
        let own = self.clone();
        move |event: MouseEvent| {
            event.stop_propagation();
            let (presses, window) = (own.presses(), own.name());
            if presses.are_followed_by(&event, window) {
                return;
            }
            // Where it leads is the pointer's of the main window to know.
            presses.counts(&event, window, Leads::default());
            own.model.close_opened(|_| true);
            own.model.dispatch(command.clone());
        }
    }

    /// The pointer is where `event` says; returns whether it hovers. A finger
    /// does not, and shows nothing before it pressed.
    pub(crate) fn pointer_moved(&self, event: &MouseEvent) -> bool {
        self.presses().pointer_moved(event, self.name());
        self.pointer
            .moved_to(event.pointer_kind, (event.x, event.y));
        self.pointer.hovers()
    }

    pub(crate) fn pointer_hovers(&self) -> bool {
        self.pointer.hovers()
    }

    pub(crate) fn pointer_left(&self) {
        self.pointer.left();
    }

    /// [`Presses::has_pressed`] here.
    pub(crate) fn has_pressed(&self, event: &KeyboardEvent) -> bool {
        self.presses().has_pressed(event, self.name())
    }

    pub(crate) fn key_let_go(&self, event: &KeyboardEvent) {
        self.presses().key_let_go(event);
    }

    /// Whether it has the keyboard. What is held as that goes comes up
    /// elsewhere.
    pub(crate) fn has_keyboard(&self, has: bool) {
        if self.had_keyboard.swap(has, Ordering::Relaxed) && !has {
            self.presses().let_go_of_keys(self.name());
        }
    }
}
