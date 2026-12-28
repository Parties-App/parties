//! The window the shell runs in: frameless, with the title bar drawn by the
//! shell itself, rendered with wgpu.
//!
//! [`run`] opens it on a view model, which is all a fixture needs.
//! [`run_with`] is for the platform shell, which also decides where the
//! window opens, whether it takes the focus, what a close does, and has
//! work of its own for the window's thread ([`StartOptions`], [`Host`]).
//! On Android the window is that of an activity, and `run_in` opens it.
//! It has the application of a desktop or that of a phone ([`Form`]).
//!
//! # The window of a popped-out stream
//!
//! Each stream that was popped out ([`ShellModel::popped_out`]) has a window of
//! its own of the same application: small, without a frame, drawing [`PopOut`]
//! of that stream on the same view model. The root of the main window opens it
//! when the state says that the stream is in one, once for each time it says so
//! ([`follow_pop_outs`]); the window closes itself when the state no longer
//! does. Where it opens is said in [`ShellModel::open_own_windows`]: where it
//! was before, and on no other of these windows. It opens complete, as the main
//! window does ([`open_complete`], in [`mount_pop_out`]). [`StreamWindows`] has
//! what the platform shell tells of the screens for it.
//!
//! These windows are always above the others and are shown without taking the
//! keyboard focus, which stays with the program the user is in: a game, or
//! the main window. One thing the toolkit cannot do is the platform
//! shell's ([`HoldShape`]): its resize by an edge does not keep
//! proportions. Without it a window takes any shape its edges are
//! dragged to.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use lurq::{
    app::{
        App, Tree,
        app_state::WindowOptions,
        component::Component,
        ctx::{Ctx, Timeout},
        wgpu_render::WgpuRenderEngine,
        winit_shell::WinitWindow,
    },
    core::{Locale, effect::Effect},
    node::Element,
};

pub use self::{
    app_events::{AppState, OnAppState, OnLink},
    clipboard::Clipboard,
    edit::{EditCommand, shortcut},
    form::{Form, app, frameless},
    glyph_sheet::{MAX_ATLAS_HEIGHT, MAX_SHEET_HEIGHT},
    gpu_memory::{
        GPU_MEMORY_INTERVAL, GpuAllocations, GpuMemory, MAX_GPU_MEMORY_KINDS, OnGpuMemory,
    },
    host::{AskFullScreen, ChangeFullScreen, Host},
    message::run_message,
    renderer::{FAILURE_FORGOTTEN, FailedFrames, MAX_FAILED_FRAMES, Renderer},
    screens::{AskScreens, Screens, StreamWindows},
};
pub use crate::components::pop_out::{HoldShape, NativeWindow};
/// Opens an address in the browser of the system, for a shell that has no
/// way of its own. What is opened is checked before it comes here
/// ([`parties_proto::links::is_link`]).
pub use lurq::app::open_url::open_url;
#[cfg(target_os = "android")]
pub use lurq::app::winit_shell::AndroidApp;

use self::{app_events::AppListener, card::CardOfReports, gpu_memory::GpuMemoryProbe};
use crate::{
    PopOut, Shell, ShellModel,
    components::pop_out::{self, PopOutProps, place_of},
    l10n,
    model::{Desk, ScaledPlace},
    theme,
    theme::metrics::{WINDOW_HEIGHT, WINDOW_WIDTH},
};

mod app_events;
mod card;
mod clipboard;
mod edit;
mod form;
mod glyph_sheet;
mod gpu_memory;
mod host;
mod menu;
mod message;
mod renderer;
mod screens;

/// An empty tree that renders with wgpu (Direct3D 12 on Windows).
pub fn tree() -> Tree {
    tree_with(None)
}

/// An empty tree that renders with wgpu and has the keyframes of the
/// interface's motion. With `on_gpu_memory`, the renderer gives it what it
/// holds on the graphics card, at most every [`GPU_MEMORY_INTERVAL`] while
/// the window draws. No error of the card and no number of glyphs ends the
/// program ([`Renderer`]).
pub fn tree_with(on_gpu_memory: Option<OnGpuMemory>) -> Tree {
    let mut tree = Tree::new();
    theme::motion::install(&mut tree);
    let failed = FailedFrames::default();
    tree.set_render_engine_factory(move || {
        let mut engine = renderer::with_present_mode(WgpuRenderEngine::new());
        engine.add_frame_extension(CardOfReports);
        if let Some(on_report) = &on_gpu_memory {
            engine.add_frame_extension(GpuMemoryProbe::new(Arc::clone(on_report)));
        }
        Box::new(Renderer::new(engine, failed.clone()))
    });
    tree
}

/// Longer than any way in of the interface: what [`open_complete`] moves
/// the clock of the movements on by.
const OPENING: Duration = Duration::from_secs(2);

/// Makes the window open complete: call it once, after the root is mounted
/// in `tree` and before the window is made.
///
/// What comes in with a movement plays it from the moment it is mounted,
/// and at the start everything is mounted at once: the whole window would
/// fade and rise into place in its first third of a second, which is no
/// movement of anything the user did. The window has no opening movement
/// of its own: the system shows a new window with its own. So the first
/// pass is made here, without a window, at a clock that is then moved
/// past every way in; a way in that has ended is never played again. What
/// is mounted later (a dialog, a row, the next view) comes in as it
/// should.
///
/// `size` is what the window opens with, in logical pixels, as
/// [`StartOptions::size`]: the views lay themselves out by it.
pub fn open_complete(tree: &mut Tree, app: &mut App, size: Option<(u32, u32)>) {
    let (width, height) = size.unwrap_or((WINDOW_WIDTH, WINDOW_HEIGHT));
    tree.resize(width, height);
    let mounted = Instant::now();
    tree.set_animation_clock(Some(mounted));
    tree.pass_headless(app);
    tree.set_animation_clock(Some(mounted + OPENING));
    tree.pass_headless(app);
    tree.set_animation_clock(None);
}

/// Opens the main window on `model` and runs until it is closed. A stream
/// that is popped out gets its window, and nothing keeps that in the
/// proportions of the stream ([`run_with`] and a [`HoldShape`] do).
pub fn run(model: ShellModel) {
    run_with(model, StartOptions::default());
}

/// Opens a window for each stream that is to be in one of its own and has none
/// ([`ShellModel::open_own_windows`]). The root of the main window calls it from
/// its `render`, which is then drawn again when a stream is popped out and when
/// one of these windows closes. They close themselves. `is_hidden` says whether
/// the main window is in the tray.
///
/// [`run`] and [`run_with`] do this themselves; it is here for a root of
/// another making, such as the example's.
pub fn follow_pop_outs(ctx: &mut Ctx, model: &ShellModel, shell: &StreamWindows, is_hidden: bool) {
    if model.popped_out().is_empty() {
        return;
    }
    let window = ctx.window();
    let main = window.info();
    let screens = shell.screens(&window);
    let desk = Desk {
        main: place_of(&window).on_the_desk(main.scale_factor),
        scale: Desk::units(main.scale_factor),
        main_is_shown: !is_hidden && !main.is_minimized,
        monitors: &screens.monitors,
    };
    for (stream, opening) in model.open_own_windows(&desk) {
        let props = PopOutProps {
            model: model.clone(),
            stream,
            hold_shape: shell.hold_shape.clone(),
            icon: window.icon(),
        };
        open_pop_out(ctx, props, opening, screens.pixels);
    }
}

/// Asks for the window of a stream that was popped out. The toolkit counts
/// `pixels` for a unit of its place. The window opens above the others and
/// leaves the focus where it is.
fn open_pop_out(ctx: &Ctx, props: PopOutProps, opening: ScaledPlace, pixels: f32) {
    let ScaledPlace { place, scale } = opening;
    // The toolkit takes the size in logical pixels.
    let logical = |units: u32| (units as f32 / scale.max(0.1)).round().max(1.0) as u32;
    let size = (logical(place.width), logical(place.height));
    let physical = |at: i32| (f64::from(at) * f64::from(pixels)).round() as i32;
    let title = pop_out::title_in(&props.model.snapshot(), props.stream);
    ctx.window_opener().open_with(
        WindowOptions::new(title, size.0, size.1)
            .undecorated()
            .always_on_top()
            .no_activate()
            .position(physical(place.x), physical(place.y)),
        move |app, tree| {
            // The first pass is made before the window is: it is told
            // where that opens.
            tree.set_window_position(place.x, place.y);
            mount_pop_out(app, tree, props, size);
        },
    );
}

/// Mounts the root of the window of a popped-out stream into `tree`, the
/// tree of that window before the window is made, which opens `size`
/// large (logical pixels): it fades its controls like the main window,
/// and opens complete ([`open_complete`]): its first frame is the one it
/// settles on.
pub fn mount_pop_out(app: &mut App, tree: &mut Tree, props: PopOutProps, size: (u32, u32)) {
    theme::motion::install(tree);
    // Mounting draws once already. In the size a tree is made with that would
    // ask the system for another window than the one that was placed.
    tree.resize(size.0, size.1);
    tree.mount_root::<PopOut>(app, props);
    open_complete(tree, app, Some(size));
}

/// Work of the host, run on the window's thread.
pub type OnWake = Arc<dyn Fn() + Send + Sync>;

/// The host's answer to a close: `true` closes the window.
pub type OnClose = Arc<dyn Fn() -> bool + Send + Sync>;

/// Told that the user went back from the first page.
pub type OnBack = Arc<dyn Fn() + Send + Sync>;

/// What a host (the platform shell) gives the main window when it starts
/// it. The default is what [`run`] does.
#[derive(Default)]
pub struct StartOptions {
    /// Which application the window has: that of a desktop, if nobody says.
    pub form: Form,
    /// Where the window opens, in physical pixels of the screen; the
    /// system's choice when `None`.
    pub position: Option<(i32, i32)>,
    /// The size of the window in logical pixels; the design's when `None`.
    pub size: Option<(u32, u32)>,
    /// Open the window without giving it the keyboard focus.
    pub without_focus: bool,
    /// Make the window without showing it: it is in a tray only until
    /// [`Host::show`].
    pub hidden: bool,
    /// Asked on the window's thread when the user closes the window (the
    /// button of the title bar, Alt+F4, the taskbar): `true` closes it,
    /// which ends [`run_with`]; `false` keeps it open, for a host that
    /// hides it in a tray instead. Without it a close closes.
    pub on_close: Option<OnClose>,
    /// Told on the window's thread when the user goes back by a key, as is
    /// the "back" of a phone's system, and the application of
    /// [`Form::Phone`] has no way back left; the desktop's never calls it.
    /// The key counts as taken: what follows is the host's to do. Without
    /// it nothing follows.
    pub on_back: Option<OnBack>,
    /// Given each link the system opens the running application with, on
    /// the window's thread: on macOS, where such a link is an event of the
    /// application and not an argument of a new process. The link that
    /// started the application comes this way too.
    pub on_link: Option<OnLink>,
    /// Told on the window's thread that the application comes to the front
    /// or leaves it, on the systems that say so: those of phones.
    pub on_app_state: Option<OnAppState>,
    /// Called once on the window's thread, before the window opens, with
    /// what the host needs of it.
    pub on_start: Option<Box<dyn FnOnce(Host)>>,
    /// The host's work on the window's thread: runs there every time
    /// [`Host::wake`] was called, from whichever thread. Several calls
    /// before it ran are one run.
    pub on_wake: Option<OnWake>,
    /// The window moved: its new position in physical pixels.
    pub on_moved: Option<Box<dyn FnMut(i32, i32)>>,
    /// The window changed its size, in physical pixels.
    pub on_resized: Option<Box<dyn FnMut(u32, u32)>>,
    /// Given what the renderer holds on the graphics card, at most every
    /// [`GPU_MEMORY_INTERVAL`] while the window draws.
    pub on_gpu_memory: Option<OnGpuMemory>,
    /// What the shell does for the windows of popped-out streams.
    pub stream_windows: StreamWindows,
    /// The clipboard of the text fields; the toolkit's own when `None`.
    pub clipboard: Option<Arc<dyn Clipboard>>,
    /// When the window goes into full screen or out of it
    /// ([`Host::set_full_screen`]); at once without it.
    pub change_full_screen: Option<ChangeFullScreen>,
    /// Serve lurq's MCP endpoint with the tools of [`crate::mcp`], for a
    /// test that drives the window. Without it nothing listens.
    #[cfg(feature = "mcp")]
    pub mcp: Option<crate::mcp::McpOptions>,
}

impl core::fmt::Debug for StartOptions {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("StartOptions")
            .field("form", &self.form)
            .field("position", &self.position)
            .field("size", &self.size)
            .field("without_focus", &self.without_focus)
            .field("hidden", &self.hidden)
            .finish_non_exhaustive()
    }
}

/// Where the root component leaves the [`Host`] for [`run_with`].
type HostSlot = Arc<Mutex<Option<Host>>>;

/// The properties of the root of a hosted window. They never change.
#[derive(Clone)]
struct HostedProps {
    model: ShellModel,
    form: Form,
    on_back: Option<OnBack>,
    on_wake: Option<OnWake>,
    on_close: Option<OnClose>,
    app_listener: AppListener,
    /// Whether the window starts hidden.
    hidden: bool,
    stream_windows: StreamWindows,
    change_full_screen: Option<ChangeFullScreen>,
    host: HostSlot,
}

/// The root is mounted once: its properties are the same for as long as
/// the window lives.
impl PartialEq for HostedProps {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.host, &other.host)
    }
}

/// The application, with what a host hangs on the window: a timer of no length
/// that runs the host's work on the window's thread, and the answer to a
/// close. On a desktop it also opens the windows of the streams that were popped
/// out.
struct Hosted {
    /// Whether the window is hidden, as its [`Host`] says.
    is_hidden: Arc<AtomicBool>,
    /// Kept so that the timer lives as long as the window.
    _wake: Timeout,
    /// Kept so that the toolkit's own words follow the language.
    _speaks: Effect,
}

impl Component for Hosted {
    type Props = HostedProps;

    fn create(ctx: &mut Ctx) -> Self {
        let props = ctx.props::<HostedProps>().clone();
        let on_wake = props.on_wake;
        // A timeout that is started from another thread wakes the event
        // loop, which then runs it on its own thread.
        let timer = ctx.create_timeout(Duration::ZERO, move || {
            if let Some(on_wake) = &on_wake {
                on_wake();
            }
        });
        let window = ctx.window();
        if let Some(on_close) = props.on_close {
            window.on_close_requested(move |request| {
                if on_close() {
                    request.proceed();
                }
                // A request that is dropped keeps the window open.
            });
        }
        props.app_listener.listen(&window);
        let wake: OnWake = {
            let timer = timer.clone();
            Arc::new(move || timer.start())
        };
        // The words the toolkit writes by itself follow the language of the
        // window.
        let speaks = {
            let app = ctx.app_ref().clone();
            let model = props.model.clone();
            Effect::new(move || app.set_locale(Locale::for_tag(l10n::tag(model.language()))))
        };
        let is_hidden = Arc::new(AtomicBool::new(props.hidden));
        *props.host.lock().unwrap_or_else(PoisonError::into_inner) = Some(Host {
            window,
            wake,
            hidden: Arc::clone(&is_hidden),
            change_full_screen: props.change_full_screen,
        });
        Self {
            is_hidden,
            _wake: timer,
            _speaks: speaks,
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let props = ctx.props::<HostedProps>().clone();
        if props.form == Form::Phone {
            return form::phone(ctx, props.model, props.on_back);
        }
        let is_hidden = self.is_hidden.load(Ordering::Acquire);
        follow_pop_outs(ctx, &props.model, &props.stream_windows, is_hidden);
        ctx.mount::<Shell>(props.model)
    }
}

/// Opens the main window on `model` as a host wants it, and runs until it
/// is closed. It is [`run`] with what a platform shell adds: a place on
/// the screen, a start that leaves the focus where it is, a say in whether
/// a close closes, and a way to run its own work on the window's thread.
pub fn run_with(model: ShellModel, options: StartOptions) {
    main_window(&model, options).run();
}

/// [`run_with`] in an activity of Android, the one `android_main` is given:
/// the system makes the window there and says how large it is, so the place
/// and the size of the options count for nothing.
#[cfg(target_os = "android")]
pub fn run_in(activity: AndroidApp, model: ShellModel, options: StartOptions) {
    main_window(&model, options).run_in(activity);
}

/// The main window of [`run_with`] on `model`, complete and not opened: its
/// application, its tree, and what its host holds. Without a window of the
/// system it is what a test looks at.
pub fn mounted(model: &ShellModel, options: &StartOptions) -> (App, Tree, Option<Host>) {
    let mut app = options.form.app();
    if let Some(clipboard) = &options.clipboard {
        clipboard::install(&app, clipboard);
    }
    let mut tree = tree_with(options.on_gpu_memory.clone());
    let slot = HostSlot::default();
    tree.mount_root::<Hosted>(
        &mut app,
        HostedProps {
            model: model.clone(),
            form: options.form,
            on_back: options.on_back.clone(),
            on_wake: options.on_wake.clone(),
            on_close: options.on_close.clone(),
            app_listener: AppListener {
                on_link: options.on_link.clone(),
                on_state: options.on_app_state.clone(),
            },
            hidden: options.hidden,
            stream_windows: options.stream_windows.clone(),
            change_full_screen: options.change_full_screen.clone(),
            host: Arc::clone(&slot),
        },
    );
    let size = options.size.unwrap_or(options.form.size());
    open_complete(&mut tree, &mut app, Some(size));
    let host = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
    #[cfg(feature = "mcp")]
    if let Some(mcp) = options.mcp.clone() {
        let handle = crate::mcp::enable(&mut tree, model, host.clone(), mcp);
        if handle.port() == 0 {
            eprintln!("parties: the MCP endpoint could not start");
        }
    }
    (app, tree, host)
}

/// [`mounted`] in the window of the system it opens in.
fn main_window(model: &ShellModel, options: StartOptions) -> WinitWindow {
    let (app, tree, host) = mounted(model, &options);
    if let Some(host) = &host {
        menu::name_the_menu(&app, host.clone());
    }
    if let (Some(host), Some(on_start)) = (host, options.on_start) {
        on_start(host);
    }

    let mut window = options
        .form
        .framed(WinitWindow::new(app, tree))
        // A hidden macOS application that took the focus would leave the
        // user in front of nothing.
        .with_start_without_focus(
            options.without_focus || (options.hidden && cfg!(target_os = "macos")),
        )
        .with_visible(!options.hidden);
    if let Some((width, height)) = options.size {
        window = window.with_size(width, height);
    }
    if let Some((x, y)) = options.position {
        window = window.with_position(x, y);
    }
    if let Some(on_moved) = options.on_moved {
        window = window.on_position_changed(on_moved);
    }
    if let Some(on_resized) = options.on_resized {
        window = window.on_size_changed(on_resized);
    }
    window
}
