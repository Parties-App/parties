//! Where on the screens the window of a popped-out stream opens: where a hand
//! reaches it, whatever part of the main window is on a screen.
//!
//! All of it is in the units the system lays its monitors out in, which are one
//! row of numbers for all of them: the physical pixels of Windows and Linux,
//! and the points of macOS ([`PopOutPlace::on_the_desk`]).

use super::{PopOutPlace, Proportions, Surroundings};

/// How much of a window that opens again is to be on a screen, each way and in
/// logical pixels: enough to take hold of it. The user may have left it over
/// an edge.
const REACH: u32 = 64;

/// A monitor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monitor {
    pub whole: PopOutPlace,
    /// What the taskbar, the Dock and the menu bar leave of it.
    pub work: PopOutPlace,
    /// How many units a logical pixel has there.
    pub scale: f32,
    pub is_primary: bool,
}

/// What is known as a window opens.
#[derive(Clone, Copy, Debug)]
pub struct Desk<'a> {
    pub main: PopOutPlace,
    /// Of the screen the main window is on.
    pub scale: f32,
    /// Whether the main window is neither in the tray nor in the taskbar.
    pub main_is_shown: bool,
    /// Empty where the system cannot say, as under Wayland. The main window is
    /// then all there is to go by.
    pub monitors: &'a [Monitor],
}

/// Where a window opens, and how many units a logical pixel has there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    pub place: PopOutPlace,
    pub scale: f32,
}

fn scaled(logical: u32, scale: f32) -> u32 {
    (logical as f32 * scale.max(0.1)).round().max(1.0) as u32
}

impl PopOutPlace {
    /// A place the toolkit told in pixels, in the units of a [`Desk`]. macOS
    /// lays its screens out in points, and the toolkit makes pixels of them by
    /// the scaling of the screen the window is on: those of two screens may be
    /// the same numbers.
    #[must_use]
    pub fn on_the_desk(self, scale: f32) -> Self {
        if cfg!(target_os = "macos") {
            self.divided_by(scale)
        } else {
            self
        }
    }

    fn divided_by(self, scale: f32) -> Self {
        let scale = f64::from(scale.max(0.1));
        let of = |value: f64| (value / scale).round();
        Self {
            x: of(self.x.into()) as i32,
            y: of(self.y.into()) as i32,
            width: of(self.width.into()) as u32,
            height: of(self.height.into()) as u32,
        }
    }
}

impl Desk<'_> {
    /// How many units a logical pixel has on a screen where it has `scale`
    /// physical ones ([`PopOutPlace::on_the_desk`]).
    #[must_use]
    pub fn units(scale: f32) -> f32 {
        if cfg!(target_os = "macos") {
            1.0
        } else {
            scale
        }
    }

    /// Where a window in `proportions` opens, with the windows of other streams
    /// at `open`: where it was `before` if a hand still reaches that, else
    /// inside the bottom right corner of the [area](Self::area); and on no
    /// other ([`PopOutPlace::beside`]).
    #[must_use]
    pub fn opening(
        &self,
        proportions: Proportions,
        before: Option<PopOutPlace>,
        open: &[PopOutPlace],
    ) -> Opening {
        let on_screen = self.area(proportions);
        let area = on_screen.unwrap_or(Opening {
            place: self.main,
            scale: self.scale,
        });
        let inset = scaled(PopOutPlace::INSET, area.scale);
        let inside = area.place.inset_by(inset);
        // As wide as it was, in the shape of what is shown now.
        let before = before.map(|place| place.fitted(proportions));
        let alone = before.filter(|place| self.is_in_reach(*place));
        let alone = alone.unwrap_or_else(|| {
            let width = scaled(PopOutPlace::WIDTH, area.scale);
            let width = before.map_or(width, |place| place.width);
            let new = PopOutPlace::first(area.place, proportions, width, inset);
            if on_screen.is_none() {
                return new;
            }
            let width = new.no_larger_than(inside).width;
            PopOutPlace::first(area.place, proportions, width, inset)
        });
        let place = alone.beside(Surroundings {
            area: inside,
            open,
            gap: scaled(PopOutPlace::GAP, area.scale),
            step: scaled(PopOutPlace::STEP, area.scale),
        });
        let monitor = self.monitor_of(place);
        Opening {
            place,
            scale: monitor.map_or(area.scale, |monitor| monitor.scale),
        }
    }

    /// What new windows are placed in: the part of the main window that is on
    /// the working area of its monitor, or all of that area if a first window
    /// in `proportions` has no room in the part. A main window that is on no
    /// monitor leaves the primary one. `None` where nothing is known of them.
    fn area(&self, proportions: Proportions) -> Option<Opening> {
        let own = self.monitor_of(self.main).filter(|_| self.main_is_shown);
        let part = own.and_then(|monitor| {
            let part = self.main.common_with(monitor.work)?;
            let inside = part.inset_by(scaled(PopOutPlace::INSET, monitor.scale));
            let width = scaled(PopOutPlace::WIDTH, monitor.scale);
            let height = proportions.height_for(width);
            (inside.width >= width && inside.height >= height).then_some(part)
        });
        let primary = || self.monitors.iter().find(|monitor| monitor.is_primary);
        let monitor = own.or_else(primary)?;
        Some(Opening {
            place: part.unwrap_or(monitor.work),
            scale: monitor.scale,
        })
    }

    /// The monitor that has the most of `place`.
    fn monitor_of(&self, place: PopOutPlace) -> Option<&Monitor> {
        let on = self.monitors.iter().filter_map(|monitor| {
            let part = place.common_with(monitor.whole)?;
            Some((u64::from(part.width) * u64::from(part.height), monitor))
        });
        on.max_by_key(|(size, _)| *size).map(|(_, monitor)| monitor)
    }

    /// Whether a hand can take hold of a window at `place`.
    fn is_in_reach(&self, place: PopOutPlace) -> bool {
        let mut monitors = self.monitors.iter();
        self.monitors.is_empty()
            || monitors.any(|monitor| {
                let reach = scaled(REACH, monitor.scale);
                let part = place.common_with(monitor.work);
                part.is_some_and(|part| {
                    part.width >= reach.min(place.width) && part.height >= reach.min(place.height)
                })
            })
    }
}

#[cfg(test)]
mod tests;
