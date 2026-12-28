//! The monitors of the desktop, and what the taskbar leaves of each.

use core::ptr;

use parties_ui::model::{Monitor, PopOutPlace};
use windows_sys::Win32::Foundation::{LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO,
    MonitorFromPoint, MonitorFromRect,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

/// The pixels of an inch at a scaling of 100 %.
const PLAIN_DPI: u32 = 96;

/// Whether a point of the virtual screen is on a monitor.
#[must_use]
pub fn point_on_monitor(x: i32, y: i32) -> bool {
    // SAFETY: the call takes a point by value and a documented flag
    // ("null when no monitor contains the point").
    let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) };
    !monitor.is_null()
}

/// What the system says of `monitor`; `None` when there is no such monitor (any
/// more), null among them.
fn info_of(monitor: HMONITOR) -> Option<MONITORINFO> {
    const EMPTY: RECT = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        rcMonitor: EMPTY,
        rcWork: EMPTY,
        dwFlags: 0,
    };
    // SAFETY: the call writes one `MONITORINFO`, whose size it is told in the
    // structure, and fails for a handle that is no monitor.
    let known = unsafe { GetMonitorInfoW(monitor, &raw mut info) != 0 };
    known.then_some(info)
}

/// The monitor a window at `place` is on, or the most of it; `None` when it
/// is on none.
pub(super) fn monitor_at(place: &RECT) -> Option<RECT> {
    // SAFETY: the call reads one `RECT` through a reference and answers null
    // when no monitor is there.
    let monitor = unsafe { MonitorFromRect(ptr::from_ref(place), MONITOR_DEFAULTTONULL) };
    info_of(monitor).map(|info| info.rcMonitor)
}

fn place_of(rect: RECT) -> PopOutPlace {
    let length = |from: i32, to: i32| u32::try_from(i64::from(to) - i64::from(from)).unwrap_or(0);
    PopOutPlace {
        x: rect.left,
        y: rect.top,
        width: length(rect.left, rect.right),
        height: length(rect.top, rect.bottom),
    }
}

/// How many pixels a logical one has on `monitor`; 1 when it does not say.
fn scale_of(monitor: HMONITOR) -> f32 {
    let (mut across, mut down) = (PLAIN_DPI, PLAIN_DPI);
    // SAFETY: the call writes two numbers, both alive, and fails for a handle
    // that is no monitor; it then leaves them or writes 0.
    let answer =
        unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &raw mut across, &raw mut down) };
    if answer < 0 || across == 0 {
        return 1.0;
    }
    across as f32 / PLAIN_DPI as f32
}

/// The monitors that are in use now, in pixels of the virtual screen.
#[must_use]
pub fn monitors() -> Vec<Monitor> {
    /// Notes each monitor in the list `data` points to.
    unsafe extern "system" fn note(
        monitor: HMONITOR,
        _context: HDC,
        _place: *mut RECT,
        data: LPARAM,
    ) -> i32 {
        if let Some(info) = info_of(monitor) {
            // SAFETY: `data` is the list below, which lives until the
            // enumeration returned and which nothing else touches meanwhile.
            unsafe { &mut *(data as *mut Vec<Monitor>) }.push(Monitor {
                whole: place_of(info.rcMonitor),
                work: place_of(info.rcWork),
                scale: scale_of(monitor),
                is_primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        1
    }
    let mut found: Vec<Monitor> = Vec::new();
    // SAFETY: the procedure is called during this call only, on this thread,
    // with the list that lives as long.
    unsafe {
        EnumDisplayMonitors(
            ptr::null_mut(),
            ptr::null(),
            Some(note),
            (&raw mut found) as LPARAM,
        );
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads what the system says and changes nothing.
    #[test]
    fn each_monitor_has_a_working_area_on_it_and_one_is_the_primary() {
        let all = monitors();
        for monitor in &all {
            let (whole, work) = (monitor.whole, monitor.work);
            assert!(work.width > 0 && work.width <= whole.width, "{monitor:?}");
            assert!(
                work.height > 0 && work.height <= whole.height,
                "{monitor:?}"
            );
            assert!(work.x >= whole.x && work.y >= whole.y, "{monitor:?}");
            assert!(point_on_monitor(work.x, work.y), "{monitor:?}");
            assert!((1.0..=8.0).contains(&monitor.scale), "{monitor:?}");
        }
        let primary: Vec<_> = all.iter().filter(|monitor| monitor.is_primary).collect();
        if let [primary] = primary[..] {
            assert_eq!((primary.whole.x, primary.whole.y), (0, 0));
        } else {
            assert!(all.is_empty(), "one is the primary one: {all:?}");
        }
        assert!(info_of(ptr::null_mut()).is_none());
    }
}
