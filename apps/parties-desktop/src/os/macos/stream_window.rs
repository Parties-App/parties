//! The windows of popped-out streams, each kept in the proportions of its
//! picture while the user drags an edge of it.
//!
//! AppKit does this itself for a window that has a `contentAspectRatio`, a
//! `contentMinSize` and a `contentMaxSize`. All three are about what the
//! window draws, so that a title bar, where there is one, stays around the
//! picture and is no part of it.
//!
//! **The proportions are said again all through a drag.** AppKit forgets
//! them when a window is given steps of resizing or another style, and the
//! toolkit does both: winit sets the steps as a drag begins and as it ends
//! (`windowWillStartLiveResize:`), and to say whether the window is
//! maximised, which lurq asks at every change of its size, it gives the
//! window a title bar for a moment (`is_zoomed`). Said once, they would
//! hold no drag at all. The system tells its observers in the order they
//! came, so this module's come after the window itself: they are made anew
//! each time a window is held
//! (`docs/spikes/002-macos-window-proportions.md`).
//!
//! What is kept for a window goes as that closes ([`held`]).
//!
//! The sizes of the model are pixels, those of AppKit points: they are
//! brought together with the scale of the screen the window is on, each
//! time, because the window may have changed screens.

use std::cell::RefCell;

use objc2::MainThreadMarker;
use objc2::rc::{Retained, Weak};
use objc2_app_kit::{NSApplication, NSWindow};
use objc2_foundation::NSSize;
use parties_ui::model::Proportions;
use parties_ui::window::NativeWindow;

use super::native::{Observer, on_closing, on_resizing};

/// What a drag of an edge of the stream's window is held to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    proportions: Proportions,
    /// The narrowest and the widest the picture gets, in pixels.
    widths: (u32, u32),
}

/// The smallest and the largest size of the picture, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bounds {
    smallest: NSSize,
    largest: NSSize,
}

impl Shape {
    /// The bounds on a screen with `scale` pixels to a point. The larger of
    /// the two sizes has the proportions to a fraction of a pixel.
    fn on_screen(self, scale: f64) -> Bounds {
        // A window that is on no screen says one; less is no scale.
        let scale = scale.max(1.0);
        let size = |width: u32| NSSize {
            width: f64::from(width) / scale,
            height: f64::from(self.proportions.height_for(width)) / scale,
        };
        Bounds {
            smallest: size(self.widths.0),
            largest: size(self.widths.1),
        }
    }

    /// Tells `window` to keep this shape.
    fn give_to(self, window: &NSWindow) {
        let bounds = self.on_screen(window.backingScaleFactor());
        window.setContentAspectRatio(bounds.largest);
        window.setContentMinSize(bounds.smallest);
        window.setContentMaxSize(bounds.largest);
    }
}

/// A window that is held.
struct Held {
    /// Not kept alive by this: closed, it is gone.
    window: Weak<NSWindow>,
    shape: Shape,
    _resizing: [Observer; 3],
    _closing: Observer,
}

impl Held {
    /// Whether it is of `window`. One that is gone is none.
    fn is_of(&self, window: &NSWindow) -> bool {
        let held = self.window.load();
        held.is_some_and(|held| core::ptr::eq(Retained::as_ptr(&held), window))
    }
}

thread_local! {
    /// The windows that are held, each once, on the thread of the windows.
    static HELD: RefCell<Vec<Held>> = const { RefCell::new(Vec::new()) };
}

/// The window that draws into `view`, if it is one of this client. The
/// number is compared and never followed, so that one of a window that is
/// gone finds nothing. AppKit may keep a closed window for a while: it is
/// one the toolkit has taken its delegate from (winit, `windowWillClose:`).
fn window_of(view: NativeWindow, main: MainThreadMarker) -> Option<Retained<NSWindow>> {
    NSApplication::sharedApplication(main)
        .windows()
        .iter()
        .filter(|window| window.delegate().is_some())
        .find(|window| {
            window
                .contentView()
                .is_some_and(|content| Retained::as_ptr(&content) as NativeWindow == view)
        })
}

/// The size of `window` changes, or is about to: the toolkit may have made
/// it forget its shape.
fn hold_again(window: &NSWindow) {
    let shape = HELD.with_borrow(|all| {
        let held = all.iter().find(|held| held.is_of(window))?;
        Some(held.shape)
    });
    if let Some(shape) = shape {
        shape.give_to(window);
    }
}

/// `window` closes: nothing is kept for it any more, its observers included.
fn let_go(window: &NSWindow) {
    drop(taken(|held| held.is_of(window)));
}

/// The held windows `which` names, taken from [`HELD`]. They are for dropping
/// once nothing is borrowed: that takes their observers down.
fn taken(which: impl Fn(&Held) -> bool) -> Vec<Held> {
    HELD.with_borrow_mut(|all| all.extract_if(.., |held| which(held)).collect())
}

/// How many windows of this thread are held.
#[must_use]
pub fn held() -> usize {
    HELD.with_borrow(Vec::len)
}

/// Holds the window of a popped-out stream in shape: a drag of one of its
/// edges is held to `proportions` and to a picture between `narrowest` and
/// `widest` pixels wide. Call it on the main thread, and again when the
/// proportions change. Returns whether the window is held; the others that are
/// held go on as they were.
pub fn hold_shape(
    window: NativeWindow,
    proportions: Proportions,
    narrowest: u32,
    widest: u32,
) -> bool {
    let Some(window) = MainThreadMarker::new().and_then(|main| window_of(window, main)) else {
        return false;
    };
    let shape = Shape {
        proportions,
        widths: (narrowest, widest),
    };
    let held = Held {
        window: Weak::from_retained(&window),
        shape,
        _resizing: on_resizing(hold_again),
        _closing: on_closing(let_go),
    };
    // Its observers come after those of the window itself again.
    drop(taken(|held| held.is_of(&window)));
    HELD.with_borrow_mut(|all| all.push(held));
    shape.give_to(&window);
    true
}

#[cfg(test)]
mod tests {
    use parties_ui::model::{PopOutPlace, Proportions};

    use super::{Shape, hold_shape};

    fn sides(shape: Shape, scale: f64) -> [(f64, f64); 2] {
        let bounds = shape.on_screen(scale);
        [bounds.smallest, bounds.largest].map(|size| (size.width, size.height))
    }

    #[test]
    fn the_bounds_are_pixels_of_the_screen_said_in_points() {
        let wide = Shape {
            proportions: Proportions::WIDE,
            widths: (PopOutPlace::MIN_WIDTH, PopOutPlace::MAX_WIDTH),
        };
        assert_eq!(sides(wide, 1.0), [(240.0, 135.0), (3840.0, 2160.0)]);
        // Two pixels to a point: as many pixels, half the points.
        assert_eq!(sides(wide, 2.0), [(120.0, 67.5), (1920.0, 1080.0)]);
        // The width is what is bounded, in a picture that stands as well.
        let standing = Shape {
            proportions: Proportions::of(1080, 1920),
            ..wide
        };
        assert_eq!(sides(standing, 2.0)[0], (120.0, 213.5));
        // What is no scale is one.
        for none in [0.0, -2.0, f64::NAN] {
            assert_eq!(sides(wide, none), sides(wide, 1.0));
        }
    }

    #[test]
    fn the_largest_size_has_the_proportions_of_any_picture() {
        for (width, height) in [(1366, 768), (640, 480), (3440, 1440), (333, 1000), (9, 1)] {
            let proportions = Proportions::of(width, height);
            let shape = Shape {
                proportions,
                widths: (PopOutPlace::MIN_WIDTH, PopOutPlace::MAX_WIDTH),
            };
            let largest = shape.on_screen(2.0).largest;
            // As AppKit makes a height of a width, against the model.
            for wide in [240_u32, 481, 1000, 3840] {
                let high = f64::from(wide) * largest.height / largest.width;
                let wanted = f64::from(proportions.height_for(wide));
                assert!((high - wanted).abs() <= 1.0, "{width}x{height}: {high}");
            }
        }
    }

    #[test]
    fn another_thread_holds_no_window() {
        // A test runs on a thread of its own; what happens on the main one
        // is in `tests/stream_window.rs`.
        assert!(!hold_shape(1, Proportions::WIDE, 240, 3840));
    }
}
