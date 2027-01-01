//! What is over the buttons of a dialog whose buttons stay in the window: how
//! much of it there is nobody knows before it is laid out, and where it is more
//! than shows it is a stop of Tab, whose keys scroll it.

use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::ctx::Ctx, components::ScrollVertical, core::Signal, layout::layout_kind::ScrollState,
};

use crate::theme::{Animated, Tokens, tokens::RADIUS_PANEL};

/// Less than this over what shows is what adding up the heights gets wrong.
const SAME: f32 = 0.5;

/// How the layout left what is over the buttons of the dialog on show.
pub(super) struct OverButtons {
    state: Mutex<ScrollState>,
    /// Whether the last render made it a stop of Tab.
    is_stop: AtomicBool,
    /// Changes when a layout says otherwise, so that it is rendered anew.
    changed: Signal<u32>,
}

impl OverButtons {
    pub(super) fn new(ctx: &mut Ctx) -> Self {
        Self {
            state: Mutex::new(ScrollState::new()),
            is_stop: AtomicBool::new(false),
            changed: ctx.signal(0),
        }
    }

    fn state(&self) -> ScrollState {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.clone()
    }

    /// Another dialog opens: it starts at its top, and is no stop before it is
    /// laid out, so that the keyboard starts on a control.
    pub(super) fn opens(&self) {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = ScrollState::new();
    }

    /// What this render knows of it. Every render asks.
    pub(super) fn now(&self) -> Scrolled {
        let _ = self.changed.get();
        let state = self.state();
        let is_stop = has_more(&state);
        self.is_stop.store(is_stop, Ordering::Relaxed);
        Scrolled { state, is_stop }
    }

    pub(super) fn after_layout(&self) {
        if has_more(&self.state()) != self.is_stop.load(Ordering::Relaxed) {
            self.changed.update(|times| *times = times.wrapping_add(1));
        }
    }
}

fn has_more(state: &ScrollState) -> bool {
    state.content_height() - state.viewport_height() > SAME
}

/// What scrolls over the buttons, as the last layout left it.
pub(super) struct Scrolled {
    state: ScrollState,
    is_stop: bool,
}

impl Scrolled {
    /// `area` called `name`, and a stop of Tab where it has more than it shows.
    pub(super) fn area(self, tokens: &Tokens, area: ScrollVertical, name: &str) -> ScrollVertical {
        let area = area.with_scroll_state(self.state).id("prompt-scroll");
        if !self.is_stop {
            return area;
        }
        area.describe("a11y_name", name)
            .tab_index(0)
            .focusable(true)
            .focus_on_press(false)
            // The ring follows the corners of the dialog, which has more under it.
            .corner_radius_top_left(RADIUS_PANEL)
            .corner_radius_top_right(RADIUS_PANEL)
            .ringed(tokens.focus_ring)
    }
}
