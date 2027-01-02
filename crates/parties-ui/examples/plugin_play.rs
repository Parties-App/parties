//! Plays the finished package of a plugin and takes pictures of its pages.
//!
//! ```text
//! cargo run -p parties-pack -- build plugins/poker target/poker.pplug
//! cargo run --release -p parties-ui --example plugin_play -- target/poker.pplug steps.txt target/shots --position -2400,100
//! ```
//!
//! Nothing of what is seen is made up here: both parts of the package run in their
//! sandboxes, each page hears what the server part says to it, the pictures and
//! the texts are those of the package, and the client's renderer draws the pages.
//! Only the party around them is that of this program ([`party`]). What its
//! members do, and when a picture is taken, is in the second file ([`steps`] has the
//! words). The pictures go into the folder that is named third.
//!
//! Without `--release` a picture holds up the window for a second, and those of a
//! motion come too late. The window draws for the first time some two seconds after
//! the start; a picture before that is black, so the steps begin with a `wait`.
//!
//! Options behind them:
//!
//! - `--light <name>`: Night when omitted, or Ember, Smoke, Ocean, Dusk, Rose,
//!   Honey, Moss.
//! - `--position <x>,<y>`: where the window opens, in screen coordinates. It takes
//!   no focus, and is drawn outside of every screen as well.
//! - `--touch`: for fingers; `--still`: with less motion.
//!
//! A picture is in physical pixels. On a display that is scaled, set the variable
//! `__COMPAT_LAYER=DpiUnaware` for as many as logical ones (Windows only).

#[path = "plugin_play/pages.rs"]
mod pages;
#[path = "plugin_play/party.rs"]
mod party;
#[path = "plugin_play/play.rs"]
mod play;
#[path = "plugin_play/steps.rs"]
mod steps;

use std::{
    path::PathBuf,
    process::exit,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use lurq::{
    app::{component::Component, ctx::Ctx, window::WindowHandle, winit_shell::WinitWindow},
    components::{Row, Stack},
    node::Element,
};
use parties_ui::{
    components::plugin_page::{PageBoard, PluginPageView},
    theme::{LightId, Tokens},
    window,
};

use pages::Place;
use steps::{Steps, pair};

/// Between the pages in the window.
const GAP: f32 = 12.0;

/// The window, once it is there, for what runs outside of it.
pub type WindowSlot = Arc<OnceLock<WindowHandle>>;

/// What was typed.
struct Options {
    package: PathBuf,
    steps: PathBuf,
    shots: PathBuf,
    light: LightId,
    position: Option<(i32, i32)>,
    touch: bool,
    still: bool,
}

impl Options {
    fn read(mut arguments: impl Iterator<Item = String>) -> Option<Self> {
        let mut options = Self {
            package: arguments.next()?.into(),
            steps: arguments.next()?.into(),
            shots: arguments.next()?.into(),
            light: LightId::default(),
            position: None,
            touch: false,
            still: false,
        };
        while let Some(option) = arguments.next() {
            match option.as_str() {
                "--touch" => options.touch = true,
                "--still" => options.still = true,
                "--position" => options.position = Some(pair(&arguments.next()?, ',')?),
                "--light" => {
                    let name = arguments.next()?;
                    let is_named = |light: &LightId| format!("{light:?}") == name;
                    options.light = LightId::ALL.into_iter().find(is_named)?;
                }
                _ => return None,
            }
        }
        Some(options)
    }
}

/// How long the window worked since it was asked last.
pub struct Work {
    since: Instant,
    frames: u32,
    worked: Duration,
    longest: Duration,
}

impl Work {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            frames: 0,
            worked: Duration::ZERO,
            longest: Duration::ZERO,
        }
    }

    fn frame(&mut self, work: Duration) {
        self.frames += 1;
        self.worked += work;
        self.longest = self.longest.max(work);
    }

    /// Says it, and begins anew.
    pub fn take(&mut self) -> String {
        let passed = self.since.elapsed().as_secs_f64();
        let share = 100.0 * self.worked.as_secs_f64() / passed;
        let told = format!(
            "{} frames in {passed:.1} s, {share:.1} % of the window's time, the longest {:.1} ms",
            self.frames,
            self.longest.as_secs_f64() * 1_000.0
        );
        *self = Self::new();
        told
    }
}

/// The pages beside each other.
struct Table;

#[derive(Clone)]
struct TableProps {
    places: Vec<Place>,
    light: LightId,
    window: WindowSlot,
}

/// It is mounted once.
impl PartialEq for TableProps {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Component for Table {
    type Props = TableProps;

    fn create(ctx: &mut Ctx) -> Self {
        let window = ctx.window();
        // It is the only one.
        let _ = ctx.props::<TableProps>().window.set(window);
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let props = ctx.props::<TableProps>().clone();
        ctx.provide_if_changed(Tokens::for_light(props.light));
        let pages = (0..).zip(props.places).map(|(at, place)| {
            let (width, height) = place.size;
            let board: PageBoard = place.board;
            let view = Element::component_keyed::<PluginPageView>(format!("page {at}"), board);
            Stack::new().size(width as f32, height as f32).child(view)
        });
        Row::new().spacing(GAP).with_children(pages)
    }
}

fn give_up(why: &str) -> ! {
    eprintln!("{why}");
    exit(1)
}

fn main() {
    let Some(options) = Options::read(std::env::args().skip(1)) else {
        eprintln!(
            "plugin_play <file.pplug> <steps> <folder for the pictures>, and the options of the source"
        );
        exit(2);
    };
    let read = |path: &PathBuf| {
        let why = |error| give_up(&format!("{}: {error}", path.display()));
        std::fs::read(path).unwrap_or_else(why)
    };
    let steps = String::from_utf8_lossy(&read(&options.steps)).into_owned();
    let steps = Steps::read(&steps).unwrap_or_else(|why| give_up(&why));
    let package = read(&options.package);
    std::fs::create_dir_all(&options.shots).unwrap_or_else(|error| give_up(&error.to_string()));

    let places: Vec<Place> = steps
        .shown()
        .map(|(member, size)| Place::new(member, size, options.touch))
        .collect();
    let widths = places.iter().map(|place| place.size.0 as f32 + GAP);
    let width = (widths.sum::<f32>() - GAP).max(1.0) as u32;
    let height = places.iter().map(|place| place.size.1).max().unwrap_or(1);
    let (slot, work) = (WindowSlot::default(), Arc::new(Mutex::new(Work::new())));

    let mut app = window::app();
    let mut tree = window::tree();
    let (x, y) = options.position.unwrap_or_default();
    tree.set_window_position(x, y);
    let props = TableProps {
        places: places.clone(),
        light: options.light,
        window: slot.clone(),
    };
    tree.mount_root::<Table>(&mut app, props);
    window::open_complete(&mut tree, &mut app, Some((width, height)));
    let works = Arc::clone(&work);
    let shell = window::frameless(WinitWindow::new(app, tree))
        .with_min_size(1, 1)
        .with_size(width, height)
        .with_position(x, y)
        .with_start_without_focus(true)
        .on_paint(move |tree, _since_last, _report| {
            let profile = tree.last_profile();
            let waited = profile.render.acquire + profile.render.present;
            let work = profile.total.saturating_sub(waited);
            works
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .frame(work);
        });

    let runtime =
        tokio::runtime::Runtime::new().unwrap_or_else(|error| give_up(&error.to_string()));
    let stage = play::Stage {
        places,
        width,
        window: slot,
        shots: options.shots,
        work,
        touch: options.touch,
        still: options.still,
    };
    runtime.spawn(async move {
        let played = play::play(stage, &package, steps).await;
        if let Err(why) = played {
            give_up(&why);
        }
        exit(0);
    });
    shell.run();
}
