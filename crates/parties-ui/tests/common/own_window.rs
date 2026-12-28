//! The windows of popped-out streams, without a window: the tree of each, on
//! the view model of the main one, as the shell mounts it.

use lurq::{
    app::{App, Tree, events::MouseButton},
    layout::quad::QuadContent,
};
use parties_ui::{
    PopOut, ShellModel,
    components::pop_out::PopOutProps,
    model::{self, PopOutPlace, StreamName},
    theme,
};

use super::Harness;

/// The size a window has that nobody placed, in pixels.
pub const SIZE: (u32, u32) = (480, 270);

/// Where the main window is in these tests, and how large.
pub const MAIN: PopOutPlace = PopOutPlace {
    x: 0,
    y: 0,
    width: super::WIDTH,
    height: super::HEIGHT,
};

pub struct Window {
    pub app: App,
    pub tree: Tree,
    pub stream: StreamName,
}

impl Window {
    /// The window of the first stream of `model` that has one, wherever it is.
    pub fn on(model: &ShellModel) -> Self {
        let stream = model.popped_out()[0];
        Self::with(PopOutProps::plain(model.clone(), stream), None)
    }

    /// The window that `props` belong to, which is told where it opens before
    /// anything is mounted.
    pub fn with(props: PopOutProps, place: Option<PopOutPlace>) -> Self {
        let stream = props.stream;
        let mut app = App::new();
        theme::install(&mut app);
        let mut tree = Tree::new();
        if let Some(place) = place {
            tree.set_window_position(place.x, place.y);
        }
        // As the window gives it to the views; and as still as a window
        // can be, so that what a pass lays out is where it stays.
        theme::motion::install(&mut tree);
        app.theme().set_reduced_motion(Some(true));
        let (width, height) = place.map_or(SIZE, |place| (place.width, place.height));
        tree.resize(width, height);
        tree.mount_root::<PopOut>(&mut app, props);
        let mut window = Self { app, tree, stream };
        window.pass();
        window
    }

    /// The windows the main one opens now.
    pub fn opened(model: &ShellModel) -> Vec<Self> {
        let desk = model::Desk {
            main: MAIN,
            scale: 1.0,
            main_is_shown: true,
            monitors: &[],
        };
        let new = model.open_own_windows(&desk).into_iter();
        new.map(|(stream, opening)| {
            let props = PopOutProps::plain(model.clone(), stream);
            Self::with(props, Some(opening.place))
        })
        .collect()
    }

    pub fn pass(&mut self) {
        self.tree.pass_headless(&mut self.app);
    }

    pub fn exists(&mut self, id: &str) -> bool {
        self.tree.get_element_by_id(id).is_some()
    }

    /// Whether the window has asked the toolkit to close it: it does so
    /// in the one place that marks it as closed. The request itself goes to a
    /// window these tests do not have.
    pub fn closed(&mut self) -> bool {
        self.tree
            .get_element_by_id("pop-out")
            .is_some_and(|root| root.has_class("closed"))
            && !self.exists("pop-out-picture")
            && !self.exists("pop-out-controls")
    }

    pub fn bounds(&mut self, id: &str) -> (f32, f32, f32, f32) {
        let bounds = self
            .tree
            .get_element_by_id_mut(id)
            .unwrap_or_else(|| panic!("no element with id {id}"))
            .bounds()
            .unwrap_or_else(|| panic!("element {id} is not laid out"));
        (bounds.x, bounds.y, bounds.width, bounds.height)
    }

    pub fn middle(&mut self, id: &str) -> (f32, f32) {
        let (x, y, width, height) = self.bounds(id);
        (x + width / 2.0, y + height / 2.0)
    }

    /// The pointer comes over the window.
    pub fn hover(&mut self) {
        self.tree.mouse_move(200.0, 150.0);
        self.pass();
    }

    pub fn click(&mut self, id: &str) {
        let at = self.middle(id);
        self.tree.mouse_move(at.0, at.1);
        self.click_here(at);
    }

    /// A press of the mouse at `at`, where it is already.
    pub fn click_here(&mut self, (x, y): (f32, f32)) {
        self.tree.mouse_down(x, y, MouseButton::Left);
        self.tree.mouse_up(x, y, MouseButton::Left);
        self.pass();
    }

    /// The same for one of the controls, which are there once the pointer is.
    pub fn click_control(&mut self, id: &str) {
        self.hover();
        self.click(id);
    }

    /// How many live pictures the window paints.
    pub fn pictures(&self) -> usize {
        pictures(&self.tree)
    }

    /// Where it is on the screen, in pixels.
    pub fn place(&self) -> PopOutPlace {
        let info = self.tree.window().handle().info();
        PopOutPlace {
            x: info.x,
            y: info.y,
            width: info.resolved_width as u32,
            height: info.resolved_height as u32,
        }
    }

    pub fn title(&self) -> String {
        let title = self.tree.window().handle().title();
        title.unwrap_or_default()
    }
}

/// How many live pictures `tree` paints.
pub fn pictures(tree: &Tree) -> usize {
    tree.painted_quads()
        .into_iter()
        .filter(|quad| matches!(quad.content, QuadContent::Video { .. }))
        .count()
}

/// The main window with every window of a stream, opened and closed as the
/// shell and the toolkit do.
pub struct Desk {
    pub shell: Harness,
    pub windows: Vec<Window>,
    /// How many were opened so far.
    pub opened: usize,
}

impl Desk {
    pub fn new(shell: Harness) -> Self {
        let mut desk = Self {
            shell,
            windows: Vec::new(),
            opened: 0,
        };
        desk.pass();
        desk
    }

    /// Draws all of them, until each heard of what the others did.
    pub fn pass(&mut self) {
        for _ in 0..2 {
            self.shell.pass();
            self.windows.iter_mut().for_each(Window::pass);
            self.windows.retain_mut(|window| !window.closed());
            let new = Window::opened(&self.shell.model);
            self.opened += new.len();
            self.windows.extend(new);
        }
    }

    pub fn send(&mut self, command: parties_ui::Command) {
        self.shell.model.dispatch(command);
        self.pass();
    }

    /// The window of `stream`, which has exactly one.
    pub fn of(&mut self, stream: StreamName) -> &mut Window {
        let mut of = self.windows.iter_mut().filter(|it| it.stream == stream);
        let window = of.next().unwrap_or_else(|| panic!("{stream:?} has none"));
        assert!(of.next().is_none(), "{stream:?} has two");
        window
    }

    /// The streams with a window, in the order these were opened.
    pub fn streams(&self) -> Vec<StreamName> {
        self.windows.iter().map(|window| window.stream).collect()
    }
}
