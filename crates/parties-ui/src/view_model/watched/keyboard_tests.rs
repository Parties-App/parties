//! The keyboard on its way between the canvas and the strip, when the moment to take
//! it is over.

use std::time::{Duration, Instant};

use lurq::{
    app::{App, Tree},
    core::NodeId,
};

use super::PassedTo;
use crate::{
    Shell, ShellModel,
    fixtures::{Pictures, glass_canvas, glass_join},
    model::ShellState,
    theme,
};

struct Window {
    app: App,
    tree: Tree,
    model: ShellModel,
    clock: Instant,
}

impl Window {
    /// A still window on `state`, without the keyboard on anything.
    fn on(state: ShellState) -> Self {
        let mut app = App::new();
        theme::install(&mut app);
        app.theme().set_reduced_motion(Some(true));
        let mut tree = Tree::new();
        theme::motion::install(&mut tree);
        tree.resize(1440, 900);
        let model = ShellModel::new(state);
        tree.mount_root::<Shell>(&mut app, model.clone());
        let clock = Instant::now();
        let mut window = Self {
            app,
            tree,
            model,
            clock,
        };
        window.draws();
        window
    }

    /// Draws until the keyboard is where it is led, and its ring, which fades in a
    /// still window too, is there.
    fn draws(&mut self) {
        for _ in 0..5 {
            self.clock += Duration::from_secs(1);
            self.tree.set_animation_clock(Some(self.clock));
            self.tree.pass_headless(&mut self.app);
        }
    }

    fn shows(&mut self, state: &ShellState) {
        self.model.apply(state.clone());
        self.draws();
    }

    fn keyboard_on(&self) -> Option<NodeId> {
        self.tree.focused_element().map(|element| element.node_id())
    }
}

fn three_on_the_canvas() -> ShellState {
    glass_canvas(&Pictures::none(), 3)
}

fn both_ways(state: &ShellState) -> [PassedTo; 2] {
    let stream = state.watching.streams[0].name();
    [PassedTo::Canvas, PassedTo::Strip(stream)]
}

#[test]
fn what_is_passed_on_is_taken_at_once_and_the_window_rests() {
    let state = three_on_the_canvas();
    for to in both_ways(&state) {
        let mut window = Window::on(state.clone());
        assert_eq!(window.keyboard_on(), None);
        window.model.passes_the_keyboard(to);
        window.draws();
        assert!(window.keyboard_on().is_some(), "{to:?}");
        assert!(!window.tree.needs_redraw(), "{to:?}");
        assert!(!window.tree.has_active_timeline(), "{to:?}");
    }
}

/// The canvas and the strip went before they took it, and come back much later.
#[test]
fn what_nobody_took_leads_nowhere_when_the_canvas_comes_again() {
    let watched = three_on_the_canvas();
    let mut nothing = watched.clone();
    nothing.watching.retain(|_| false);
    for to in both_ways(&watched) {
        let mut window = Window::on(nothing.clone());
        window.model.passes_the_keyboard(to);
        window.draws();
        window.shows(&watched);
        assert_eq!(window.keyboard_on(), None, "{to:?}");
    }
}

/// A dialog opens before it is taken, and is closed much later.
#[test]
fn what_a_dialog_came_before_leads_nowhere_when_it_is_closed() {
    let state = three_on_the_canvas();
    let mut asks = state.clone();
    asks.join = glass_join(&Pictures::none()).join;
    for to in both_ways(&state) {
        let mut window = Window::on(state.clone());
        window.model.passes_the_keyboard(to);
        window.shows(&asks);
        window.shows(&state);
        assert_eq!(window.keyboard_on(), None, "{to:?}");
    }
}
