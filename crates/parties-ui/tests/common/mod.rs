//! The headless harness the test files share: the tree is built and laid
//! out without a window, and driven with the same pointer input a person
//! gives it.
//!
//! The window of [`Harness::with`] moves as little as a window can
//! (reduced motion): what a test finds after a pass is where it stays. A
//! test of the motion itself takes [`Harness::moving`], whose clock stands
//! still until the test moves it with [`Harness::advance`].

#![allow(dead_code, reason = "each test file uses its own part of the harness")]

pub mod at_rest;
pub mod audit;
pub mod authors;
pub mod canvas;
#[cfg(windows)]
pub mod card;
pub mod chat;
pub mod colours;
pub mod dice;
pub mod entrance;
pub mod key;
pub mod links;
pub mod looks;
pub mod own;
pub mod own_camera;
pub mod own_window;
pub mod page;
pub mod page_controls;
pub mod page_turns;
pub mod people;
pub mod phone;
pub mod phone_chat;
pub mod phone_reports;
pub mod plugin_settings;
pub mod presses;
pub mod reports_page;
pub mod room;
pub mod scene;
pub mod screens;
pub mod strip;
pub mod viewer;
pub mod voice;
pub mod volume;

use std::time::{Duration, Instant};

use lurq::{
    app::{App, Tree, events::MouseButton},
    layout::quad::Quad,
};
use parties_ui::{
    Shell, ShellModel,
    fixtures::{self, Pictures},
    model::{
        PartySettingsPage, SettingsPage, ShellState, StreamName, StreamSource, StreamView, UserId,
    },
    theme,
};

pub const WIDTH: u32 = 1440;
pub const HEIGHT: u32 = 900;

/// The stream the fixtures begin with: Ivan's screen.
pub const SCREEN: StreamName = (UserId(4), StreamSource::Screen);

/// What lies on the picture of a stream in the window: its name ends in
/// whose stream it is.
pub fn on_cell(what: &str, (owner, source): StreamName) -> String {
    format!("{what}-{}-{}", owner.0, source.slug())
}

pub struct Harness {
    pub app: App,
    pub tree: Tree,
    pub model: ShellModel,
    /// The time the animations of a moving window are drawn at; `None`
    /// for a still one, which goes by the wall clock.
    clock: Option<Instant>,
}

/// Brings the pointer over the picture of the stream `tree` shows; says
/// whether it shows one.
pub fn over_stream(app: &mut App, tree: &mut Tree) -> bool {
    let area = named(tree, "stream-view").and_then(|id| tree.get_element_by_id_mut(&id)?.bounds());
    if let Some(area) = &area {
        tree.mouse_move(area.x + area.width * 0.4, area.y + area.height * 0.6);
        tree.pass_headless(app);
    }
    area.is_some()
}

/// What a test means by `id`, by its name in the tree. What lies on a
/// watched stream goes by its plain name in these tests: on the whole screen
/// it has that name, in the window that of the first cell which has one
/// ([`on_cell`]). What got no room is not there: nothing of it is drawn.
fn named(tree: &Tree, id: &str) -> Option<String> {
    let nodes = audit::nodes(tree);
    let mut drawn = nodes.iter().filter(|node| !node.dropped);
    let mut of_cell = None;
    let exact = drawn.any(|node| {
        let name = node.id.as_deref().unwrap_or_default();
        if of_cell.is_none() && without_cell(name) == id {
            of_cell = Some(name.to_owned());
        }
        name == id
    });
    if exact { Some(id.to_owned()) } else { of_cell }
}

/// `name` without whose stream it is about: "stream-volume-4-screen-slider"
/// is "stream-volume-slider".
fn without_cell(name: &str) -> String {
    let mut parts: Vec<&str> = name.split('-').collect();
    let whose = parts
        .windows(2)
        .position(|pair| pair[0].parse::<u64>().is_ok() && ["screen", "camera"].contains(&pair[1]));
    if let Some(at) = whose.filter(|_| name.starts_with("stream-")) {
        parts.drain(at..at + 2);
    }
    parts.join("-")
}

/// A tree for the views, as the window gives it to them: with the
/// keyframes of the interface's motion. `moving` says whether the window
/// moves as designed, or as little as it can.
pub fn tree_for(app: &App, moving: bool) -> Tree {
    app.theme().set_reduced_motion(Some(!moving));
    let mut tree = Tree::new();
    theme::motion::install(&mut tree);
    tree
}

impl Harness {
    /// The window on a party, as the chat frame of the design draws it.
    pub fn new() -> Self {
        Self::with(fixtures::glass_shell(&Pictures::none()))
    }

    /// The window on Home, as the Home frame of the design draws it.
    pub fn home() -> Self {
        Self::with(fixtures::glass_home(&Pictures::none()))
    }

    /// The window on the voice room, as the room frame of the design draws it.
    pub fn room() -> Self {
        Self::with(fixtures::glass_room(&Pictures::none()))
    }

    /// The window on a watched stream, as the stream frame of the design
    /// draws it: with the pointer over the picture, which brings who shares
    /// it and the bar of controls.
    pub fn stream() -> Self {
        Self::watching(fixtures::glass_stream(&Pictures::none()))
    }

    /// The window on `state`, in which a stream is watched, with the pointer
    /// over its picture.
    pub fn watching(state: ShellState) -> Self {
        let mut harness = Self::with(state);
        harness.over_stream();
        harness
    }

    /// Brings the pointer over the picture of the watched stream.
    pub fn over_stream(&mut self) {
        let there = over_stream(&mut self.app, &mut self.tree);
        assert!(there, "no stream is watched");
    }

    /// The same where the window may show no stream.
    pub fn over_any_stream(&mut self) {
        over_stream(&mut self.app, &mut self.tree);
    }

    /// Brings the pointer to a point of the window.
    pub fn move_to(&mut self, (x, y): (f32, f32)) {
        self.tree.mouse_move(x, y);
        self.pass();
    }

    /// The window with the join dialog open, as its frame of the design
    /// draws it.
    pub fn join() -> Self {
        Self::with(fixtures::glass_join(&Pictures::none()))
    }

    /// The window on a page of Settings.
    pub fn settings(page: SettingsPage) -> Self {
        Self::with(fixtures::glass_settings(&Pictures::none(), page))
    }

    /// The window on a page of the settings of the party, as its frame of
    /// the design draws it.
    pub fn party_settings(page: PartySettingsPage) -> Self {
        Self::with(fixtures::glass_party_settings(&Pictures::none(), page))
    }

    pub fn with(state: ShellState) -> Self {
        Self::on_model(ShellModel::new(state), false)
    }

    /// The window with all of its motion, at a clock that only
    /// [`Self::advance`] moves.
    pub fn moving(state: ShellState) -> Self {
        Self::on_model(ShellModel::new(state), true)
    }

    /// The window on `model`, which a test made with a handler of its own.
    pub fn on_model(model: ShellModel, moving: bool) -> Self {
        Self::on_model_in(model, moving, (WIDTH, HEIGHT))
    }

    /// The same in a window that never had another size than `size`.
    pub fn on_model_in(model: ShellModel, moving: bool, size: (u32, u32)) -> Self {
        let mut app = App::new();
        theme::install(&mut app);
        let mut tree = tree_for(&app, moving);
        let clock = moving.then(Instant::now);
        tree.set_animation_clock(clock);
        tree.resize(size.0, size.1);
        tree.mount_root::<Shell>(&mut app, model.clone());
        let mut harness = Self {
            app,
            tree,
            model,
            clock,
        };
        harness.pass();
        if moving {
            // What comes in with the window has come in: a test begins
            // with a window at rest.
            harness.settle();
        }
        harness
    }

    /// The first stream that is watched, as the state has it.
    pub fn first_watched(&self) -> StreamView {
        let mut watching = self.model.snapshot().watching;
        watching.streams.remove(0)
    }

    pub fn pass(&mut self) {
        self.tree.pass_headless(&mut self.app);
    }

    /// Moves the clock of a moving window on by `millis` and draws.
    pub fn advance(&mut self, millis: u64) {
        let clock = self.clock.as_mut().expect("a moving window");
        *clock += Duration::from_millis(millis);
        self.tree.set_animation_clock(Some(*clock));
        self.pass();
    }

    /// Lets everything that moves come to rest: longer than the slowest
    /// step of the motion, and a pass more for what leaves to be dropped.
    pub fn settle(&mut self) {
        self.advance(1000);
        self.advance(1000);
    }

    /// Everything the window draws right now, in logical pixels.
    pub fn quads(&mut self) -> Vec<Quad> {
        let layout = self.tree.last_layout().expect("a pass was made");
        self.tree.resolve_quads(layout)
    }

    /// The bounds of the element with `id`: x, y, width, height.
    pub fn bounds(&mut self, id: &str) -> (f32, f32, f32, f32) {
        let name = self.name(id);
        let bounds = self
            .tree
            .get_element_by_id_mut(&name)
            .unwrap_or_else(|| panic!("no element with id {id}"))
            .bounds()
            .unwrap_or_else(|| panic!("element {id} is not laid out"));
        (bounds.x, bounds.y, bounds.width, bounds.height)
    }

    pub fn exists(&mut self, id: &str) -> bool {
        named(&self.tree, id).is_some()
    }

    /// The name in the tree of what a test means by `id` ([`named`]).
    pub fn name(&self, id: &str) -> String {
        named(&self.tree, id).unwrap_or_else(|| panic!("no element with id {id}"))
    }

    pub fn has_class(&mut self, id: &str, class: &str) -> bool {
        let name = self.name(id);
        let element = self.tree.get_element_by_id(&name);
        element.is_some_and(|element| element.has_class(class))
    }

    pub fn text(&mut self, id: &str) -> String {
        let name = self.name(id);
        let element = self.tree.get_element_by_id(&name);
        let text = element.and_then(|element| element.text_content().map(str::to_owned));
        text.unwrap_or_default()
    }

    /// A press of `key`, by its name, and what the window makes of it.
    pub fn key(&mut self, key: &str) {
        self.keys(key, false);
    }

    /// The same with Shift held, where `shift` says so.
    pub fn keys(&mut self, key: &str, shift: bool) {
        let code = if key == " " { "Space" } else { key }.to_owned();
        self.tree
            .key_down(key.to_owned(), code.clone(), shift, false, false);
        self.tree.key_up(key.to_owned(), code, shift, false, false);
        self.pass();
    }

    /// The id of the element that has the keyboard, or of the nearest one
    /// around it that has an id, without whose stream it is on.
    pub fn focused(&self) -> Option<String> {
        let focused = self.tree.focused_element()?.node_id();
        let nodes = audit::nodes(&self.tree);
        let index = nodes.iter().position(|node| node.node == focused)?;
        Some(without_cell(&audit::name(&nodes, index)))
    }

    /// Whether the ring of the keyboard shows.
    pub fn ringed(&self) -> bool {
        self.tree.focus_visible()
    }

    /// A left click in the middle of the element, through hit testing.
    pub fn click(&mut self, id: &str) {
        self.press(id, 0.5, MouseButton::Left);
    }

    /// Takes hold of the slider of a watched stream's volume, in its middle.
    /// Returns where the pointer is.
    pub fn hold_the_slider(&mut self) -> (f32, f32) {
        let (x, y, width, height) = self.bounds("stream-volume-slider");
        let at = (x + width / 2.0, y + height / 2.0);
        self.move_to(at);
        self.tree.mouse_down(at.0, at.1, MouseButton::Left);
        self.pass();
        at
    }

    /// A left click on nothing: the gap between the left panel of a party
    /// and the middle one.
    pub fn click_between_panels(&mut self) {
        let (x, y, width, height) = self.bounds("left-panel");
        let (x, y) = (x + width + 2.0, y + height - 20.0);
        self.tree.mouse_move(x, y);
        self.tree.mouse_down(x, y, MouseButton::Left);
        self.tree.mouse_up(x, y, MouseButton::Left);
        self.pass();
    }

    /// The same with the right button.
    pub fn right_click(&mut self, id: &str) {
        self.press(id, 0.5, MouseButton::Right);
    }

    /// Presses `button` and lets it go, `along` the width of the element:
    /// 0 is its left edge and 1 its right one.
    pub fn press(&mut self, id: &str, along: f32, button: MouseButton) {
        let (x, y, width, height) = self.bounds(id);
        self.press_at((x + width * along, y + height / 2.0), button);
    }

    /// A left click at a point.
    pub fn click_at(&mut self, at: (f32, f32)) {
        self.press_at(at, MouseButton::Left);
    }

    /// The same with any button.
    pub fn press_at(&mut self, (x, y): (f32, f32), button: MouseButton) {
        self.tree.mouse_move(x, y);
        self.tree.mouse_down(x, y, button);
        self.tree.mouse_up(x, y, button);
        self.pass();
    }
}

/// The grid of the room divides its width by three, so its bounds are not
/// whole pixels: two lengths are the same when they are a hundredth apart.
pub fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

pub fn all_close(found: &[f32], expected: &[f32]) -> bool {
    found.len() == expected.len() && found.iter().zip(expected).all(|(a, b)| close(*a, *b))
}
