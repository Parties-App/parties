//! A window that nobody sees, drawn for a graphics card that is played. What is
//! faded as a whole is a picture of its own for that, a layer, and this tells how
//! large each of them is and what the toolkit keeps for all of them.

use std::sync::{Arc, Mutex};

use lurq::{
    app::render_engine::RenderEngine,
    layout::render_list::RenderList,
    raw_window_handle::{DisplayHandle, WindowHandle},
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    platform::windows::EventLoopBuilderExtWindows,
    window::{Window, WindowId},
};

use super::page::PageHarness;

/// A texture has so many pixels along its sides and the multiples of it.
const STEP: u32 = 64;
/// So many pictures long the toolkit keeps one that nothing is drawn into.
const IDLE: usize = 120;

/// What a picture of the window was made of.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub rects: usize,
    pub images: usize,
    /// What each layer takes of the memory of the card.
    pub layers: Vec<usize>,
    /// The same of all textures the toolkit keeps for layers.
    pub kept: usize,
}

/// The textures as lurq 0.90 keeps them (`app/dx12_render/layers.rs`): each layer of
/// a picture takes the smallest free one that is large enough, or a new one.
#[derive(Default)]
struct Pool(Vec<Texture>);

struct Texture {
    size: [u32; 2],
    /// For how many pictures nothing was drawn into it.
    idle: usize,
    is_taken: bool,
}

impl Pool {
    fn draws(&mut self, layers: &[[u32; 2]]) -> usize {
        for texture in &mut self.0 {
            texture.is_taken = false;
            texture.idle += 1;
        }
        for size in layers {
            let free = self.0.iter_mut().filter(|texture| {
                !texture.is_taken && texture.size[0] >= size[0] && texture.size[1] >= size[1]
            });
            match free.min_by_key(|texture| bytes(texture.size)) {
                Some(texture) => (texture.is_taken, texture.idle) = (true, 0),
                None => self.0.push(Texture {
                    size: stepped(*size),
                    idle: 0,
                    is_taken: true,
                }),
            }
        }
        self.0.retain(|texture| texture.idle <= IDLE);
        self.0.iter().map(|texture| bytes(texture.size)).sum()
    }
}

fn stepped(size: [u32; 2]) -> [u32; 2] {
    size.map(|side| side.next_multiple_of(STEP))
}

fn bytes([width, height]: [u32; 2]) -> usize {
    width as usize * height as usize * 4
}

#[derive(Default)]
struct Card {
    seen: Arc<Mutex<Seen>>,
    pool: Pool,
}

impl RenderEngine for Card {
    fn resize(&mut self, _width: u32, _height: u32) {}

    fn render(&mut self, list: &RenderList, _: WindowHandle<'_>, _: DisplayHandle<'_>) -> bool {
        let layers = list.layers.iter().map(|layer| layer.painted().1);
        let layers: Vec<_> = layers.collect();
        *self.seen.lock().expect("no panic") = Seen {
            rects: list.rects.len(),
            images: list.images.len(),
            layers: layers.iter().map(|size| bytes(stepped(*size))).collect(),
            kept: self.pool.draws(&layers),
        };
        true
    }
}

/// A page in that window.
pub struct Screen<'a> {
    pub harness: PageHarness,
    window: &'a Window,
    seen: Arc<Mutex<Seen>>,
}

impl<'a> Screen<'a> {
    pub fn of(mut harness: PageHarness, window: &'a Window) -> Self {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let of_card = Arc::clone(&seen);
        harness.tree.set_render_engine_factory(move || {
            Box::new(Card {
                seen: Arc::clone(&of_card),
                pool: Pool::default(),
            })
        });
        Self {
            harness,
            window,
            seen,
        }
    }

    /// The next picture.
    pub fn draws(&mut self) -> Seen {
        self.harness.tree.request_redraw();
        self.harness.tree.pass(&mut self.harness.app, self.window);
        self.seen.lock().expect("no panic").clone()
    }
}

struct Trial<F>(Option<F>);

impl<F: FnOnce(&Window)> ApplicationHandler for Trial<F> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let unseen = Window::default_attributes()
            .with_visible(false)
            .with_active(false);
        let window = event_loop.create_window(unseen).expect("a window");
        if let Some(act) = self.0.take() {
            act(&window);
        }
        event_loop.exit();
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

/// Does this with the window. Once in a program: a process has one event loop.
pub fn on_a_window(act: impl FnOnce(&Window)) {
    let event_loop = EventLoop::builder().with_any_thread(true).build();
    let event_loop = event_loop.expect("an event loop");
    event_loop.run_app(&mut Trial(Some(act))).expect("it ran");
}
