//! The application among the others on the screen.
//!
//! AppKit belongs to the main thread, which runs the window: what is asked
//! of it from another thread is not done, and says so with its answer.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEventType, NSScreen};
use objc2_core_graphics::{
    CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGMainDisplayID,
};
use objc2_foundation::{NSBundle, NSLocale, NSProcessInfo, NSRect};
use parties_ui::model::{Monitor, PopOutPlace};
use parties_ui::window::Screens;

use super::native;
use crate::services::{LinkHandler, ServiceError};

/// Whether this client runs as a bundle, with an identifier the system
/// knows it by.
#[must_use]
pub fn is_bundled() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

/// Brings the client in front of the other applications. The system may
/// refuse: since macOS 14 the application in front has a say. On the main
/// thread.
#[expect(
    deprecated,
    reason = "its successor is not there before macOS 14; from then on this one is the same"
)]
pub fn bring_to_front() {
    if let Some(main) = MainThreadMarker::new() {
        NSApplication::sharedApplication(main).activateIgnoringOtherApps(true);
    }
}

/// How long ago what the user did may lie for a close to be of their hand.
const BY_HAND_WITHIN_SECONDS: f64 = 1.0;

/// Whether the close of the window that is asked for right now is one of
/// the user at the window: a click of its red light. "Quit" in the Dock and
/// the end of the session reach the client as the same request, and mean
/// the whole client. On the main thread; `true` elsewhere.
#[must_use]
pub fn closed_by_hand() -> bool {
    let Some(main) = MainThreadMarker::new() else {
        return true;
    };
    let Some(event) = NSApplication::sharedApplication(main).currentEvent() else {
        return false;
    };
    let age = NSProcessInfo::processInfo().systemUptime() - event.timestamp();
    is_by_hand(event.r#type(), age)
}

/// Whether the last event of the application, `age` seconds old, is what
/// closes a window: the mouse or a key.
fn is_by_hand(kind: NSEventType, age: f64) -> bool {
    let of_the_user = [
        NSEventType::LeftMouseDown,
        NSEventType::LeftMouseUp,
        NSEventType::KeyDown,
        NSEventType::KeyUp,
    ];
    of_the_user.contains(&kind) && age <= BY_HAND_WITHIN_SECONDS
}

/// The languages the user set in the system, as tags, best first.
#[must_use]
pub fn preferred_languages() -> Vec<String> {
    NSLocale::preferredLanguages()
        .iter()
        .map(|language| language.to_string())
        .collect()
}

/// A screen: where it is among the others, in the points the system lays
/// them out in, and how many pixels make a point.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Screen {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    scale: f64,
}

impl Screen {
    /// Whether a point, in pixels of this screen, is on it. A window keeps
    /// its place in pixels, which are its place in points times the scale
    /// of the screen it was on.
    fn has(&self, x: i32, y: i32) -> bool {
        let (x, y) = (f64::from(x) / self.scale, f64::from(y) / self.scale);
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }

    /// The main one: the others are laid out around its top left corner.
    fn is_primary(&self) -> bool {
        self.x == 0.0 && self.y == 0.0
    }

    /// This screen for the windows of streams. AppKit measures up from the
    /// bottom of the main screen, which is `main_height` high, and tells of each
    /// screen where it is (`frame`) and what the menu bar and the Dock leave of
    /// it (`visible`). One it does not know is taken whole.
    fn monitor(&self, areas: &[(NSRect, NSRect)], main_height: f64) -> Monitor {
        let place = |[left, top, right, bottom]: [f64; 4]| PopOutPlace {
            x: left.round() as i32,
            y: top.round() as i32,
            width: (right - left).round() as u32,
            height: (bottom - top).round() as u32,
        };
        let from_the_top = |rect: &NSRect| {
            let (left, up) = (rect.origin.x, rect.origin.y);
            let top = main_height - (up + rect.size.height);
            place([left, top, left + rect.size.width, main_height - up])
        };
        let (right, bottom) = (self.x + self.width, self.y + self.height);
        let whole = place([self.x, self.y, right, bottom]);
        let mut areas = areas.iter();
        let own = areas.find(|(frame, _)| from_the_top(frame) == whole);
        Monitor {
            whole,
            work: own.map_or(whole, |(_, visible)| from_the_top(visible)),
            // They are laid out in points, which are logical pixels.
            scale: 1.0,
            is_primary: self.is_primary(),
        }
    }
}

/// The screens as they are now, for the windows of streams. On the main thread;
/// `None` elsewhere.
#[must_use]
pub fn screens_of_the_windows() -> Option<Screens> {
    let main = MainThreadMarker::new()?;
    let areas: Vec<(NSRect, NSRect)> = NSScreen::screens(main)
        .iter()
        .map(|screen| (screen.frame(), screen.visibleFrame()))
        .collect();
    let screens = screens();
    let main_height = screens.iter().find(|screen| screen.is_primary())?.height;
    let monitors = screens.iter();
    let monitors = monitors.map(|screen| screen.monitor(&areas, main_height));
    // The toolkit makes points of the place of a new window by the scaling of
    // the screen the user works on (winit 0.30, `window_delegate.rs`).
    let worked_on = NSScreen::mainScreen(main);
    Some(Screens {
        monitors: monitors.collect(),
        pixels: worked_on.map_or(1.0, |screen| screen.backingScaleFactor() as f32),
    })
}

/// Whether a place the window had, in pixels, is on a screen that is there
/// now. From any thread.
#[must_use]
pub fn point_on_screen(x: i32, y: i32) -> bool {
    screens().iter().any(|screen| screen.has(x, y))
}

/// The screens that are in use.
fn screens() -> Vec<Screen> {
    let mut displays = native::active_displays();
    if displays.is_empty() {
        displays.push(CGMainDisplayID());
    }
    displays
        .into_iter()
        .map(|display| {
            let bounds = CGDisplayBounds(display);
            let mode = CGDisplayCopyDisplayMode(display);
            let points = CGDisplayMode::width(mode.as_deref()).max(1);
            let pixels = CGDisplayMode::pixel_width(mode.as_deref()).max(points);
            Screen {
                x: bounds.origin.x,
                y: bounds.origin.y,
                width: bounds.size.width,
                height: bounds.size.height,
                scale: pixels as f64 / points as f64,
            }
        })
        .collect()
}

/// The links of `parties://`. The `Info.plist` of the bundle names the
/// scheme, and the system learns of it when it first sees the bundle: there
/// is nothing to register. A link comes as an event of the application
/// (`parties_ui::window::StartOptions::on_link`), not as an argument.
#[derive(Clone, Copy, Debug, Default)]
pub struct BundleLinks;

impl LinkHandler for BundleLinks {
    fn register(&self) -> Result<(), ServiceError> {
        if is_bundled() {
            Ok(())
        } else {
            Err(ServiceError::Unsupported)
        }
    }
}

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSPoint, NSSize};

    use super::*;

    /// A laptop's own screen, and one without small pixels to its left.
    const OWN: Screen = Screen {
        x: 0.0,
        y: 0.0,
        width: 1512.0,
        height: 982.0,
        scale: 2.0,
    };
    const LEFT: Screen = Screen {
        x: -1920.0,
        y: -98.0,
        width: 1920.0,
        height: 1080.0,
        scale: 1.0,
    };

    #[test]
    fn a_place_is_found_on_the_screen_it_was_on() {
        let (own, left) = (OWN, LEFT);
        assert!(own.has(0, 0) && own.has(3023, 1963));
        assert!(!own.has(3024, 0) && !own.has(0, 1964) && !own.has(-1, 0));
        assert!(left.has(-1920, -98) && left.has(-1, 981));
        assert!(!left.has(0, 0) && !left.has(-1921, 0));
    }

    #[test]
    fn the_menu_bar_and_the_dock_are_no_part_of_the_working_area() {
        let rect = |x: f64, y: f64, width: f64, height: f64| {
            NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
        };
        let place = |x, y, width, height| PopOutPlace {
            x,
            y,
            width,
            height,
        };
        // Up from the bottom of the laptop's screen. Its menu bar is 38 high
        // and the Dock 70; the other screen has a menu bar of 25.
        let areas = [
            (
                rect(0.0, 0.0, 1512.0, 982.0),
                rect(0.0, 70.0, 1512.0, 874.0),
            ),
            (
                rect(-1920.0, 0.0, 1920.0, 1080.0),
                rect(-1920.0, 0.0, 1920.0, 1055.0),
            ),
        ];
        let own = OWN.monitor(&areas, OWN.height);
        assert_eq!(own.whole, place(0, 0, 1512, 982));
        assert_eq!(own.work, place(0, 38, 1512, 874));
        let left = LEFT.monitor(&areas, OWN.height);
        assert_eq!(left.whole, place(-1920, -98, 1920, 1080));
        assert_eq!(left.work, place(-1920, -73, 1920, 1055));
        assert_eq!((own.is_primary, left.is_primary), (true, false));
        // One that AppKit does not tell of.
        assert_eq!(LEFT.monitor(&areas[..1], OWN.height).work, left.whole);
    }

    #[test]
    fn only_a_fresh_click_or_key_closes_by_hand() {
        assert!(is_by_hand(NSEventType::LeftMouseUp, 0.01));
        assert!(is_by_hand(NSEventType::KeyDown, 0.2));
        // A click long ago, and then "Quit" in the Dock.
        assert!(!is_by_hand(NSEventType::LeftMouseUp, 5.0));
        assert!(!is_by_hand(NSEventType::AppKitDefined, 0.0));
        assert!(!is_by_hand(NSEventType::MouseMoved, 0.0));
    }

    #[test]
    fn a_test_is_no_bundle_and_registers_nothing() {
        assert!(!is_bundled());
        assert_eq!(BundleLinks.register(), Err(ServiceError::Unsupported));
    }

    #[test]
    fn the_languages_are_tags() {
        for tag in preferred_languages() {
            assert!(!tag.is_empty() && !tag.contains(' '), "{tag}");
        }
    }
}
