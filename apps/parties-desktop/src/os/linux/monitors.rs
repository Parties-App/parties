//! The monitors of the X server, for the place the window had.

use x11rb::connection::Connection as _;
use x11rb::protocol::randr::{ConnectionExt as _, MonitorInfo};

/// Whether a point of the X screen, in pixels, is on a monitor that is in
/// use. Without an X server, or with one that does not list its monitors
/// (RandR 1.5), it is not. From any thread.
#[must_use]
pub fn point_on_monitor(x: i32, y: i32) -> bool {
    monitors().is_some_and(|monitors| monitors.iter().any(|monitor| has(monitor, x, y)))
}

fn has(monitor: &MonitorInfo, x: i32, y: i32) -> bool {
    let along = |start: i16, length: u16, at: i32| {
        (i32::from(start)..i32::from(start) + i32::from(length)).contains(&at)
    };
    along(monitor.x, monitor.width, x) && along(monitor.y, monitor.height, y)
}

/// The monitors in use, over a connection of its own: this is asked once, at
/// the start, before the window has one.
fn monitors() -> Option<Vec<MonitorInfo>> {
    let (connection, screen) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen)?.root;
    let asked = connection.randr_get_monitors(root, true).ok()?;
    Some(asked.reply().ok()?.monitors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_on_a_monitor_from_its_first_pixel_to_its_last() {
        // To the left of the first and a little lower.
        let monitor = MonitorInfo {
            x: -1920,
            y: 100,
            width: 1920,
            height: 1080,
            ..MonitorInfo::default()
        };
        for (x, y) in [(-1920, 100), (-1, 1179), (-1000, 500)] {
            assert!(has(&monitor, x, y), "{x}, {y}");
        }
        for (x, y) in [
            (-1921, 100),
            (0, 500),
            (-1000, 99),
            (-1000, 1180),
            (i32::MIN, i32::MAX),
        ] {
            assert!(!has(&monitor, x, y), "{x}, {y}");
        }
    }
}
