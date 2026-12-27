//! The windows of the client have the icon of the program.
//!
//! Windows takes the icon of a window from the window or from its class. Where
//! neither has one, the preview over the button in the taskbar showed a stock
//! icon beside the name of the client. winit gives the class none and takes
//! the icon off each window as it makes it, and lurq knows an icon as one
//! picture, which the system then scales.
//!
//! So a hook on the thread of the windows sees each one before its first
//! message and puts [`with_icon`] in front of its procedure. Where the
//! toolkit takes the icon off, which it does before it can show the window,
//! the window gets the one of the executable instead, in the size for its
//! own scaling; and again when it comes to a monitor of another scaling. The
//! class of the windows would take the hook as well and has one icon for
//! all of them, on whichever monitor each is.

use core::cell::RefCell;
use core::ptr;

use windows_sys::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CBT_CREATEWNDW, CallNextHookEx, HCBT_CREATEWND, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON,
    LR_DEFAULTCOLOR, LoadImageW, SM_CXICON, SM_CXSMICON, SendMessageW, SetWindowsHookExW, WH_CBT,
    WM_DPICHANGED, WM_NCDESTROY, WM_SETICON, WS_CHILD,
};

/// The number `parties-resources-build` gives the icon of an executable.
const ICON_RESOURCE: usize = 1;

/// The number `with_icon` is known by among the procedures of a window.
const ICON_SUBCLASS: usize = 0x5041_5249;

/// The icon of an executable, in the sizes that were asked for so far.
struct ProgramIcon {
    /// The executable, or null, which has no such icon.
    executable: HMODULE,
    /// The sides in pixels and what was read for each, null when that
    /// failed: two for each scaling a monitor had. They live as long as the
    /// program, because a window does not own its icon.
    read: Vec<(i32, HICON)>,
}

impl ProgramIcon {
    /// The icon `side` pixels wide and high; null when it cannot be read,
    /// which the log says once.
    fn at(&mut self, side: i32) -> HICON {
        if let Some((_, icon)) = self.read.iter().find(|(read, _)| *read == side) {
            return *icon;
        }
        // SAFETY: the module stays loaded, as `give_to_windows_from` asks,
        // and the name is a number in the form of `MAKEINTRESOURCE`. The
        // call takes the drawing of that size, or the nearest one and
        // scales it, and fails when there is none.
        let icon = unsafe {
            LoadImageW(
                self.executable,
                ptr::without_provenance(ICON_RESOURCE),
                IMAGE_ICON,
                side,
                side,
                LR_DEFAULTCOLOR,
            )
        };
        if icon.is_null() {
            let error = std::io::Error::last_os_error();
            tracing::warn!(side, %error, "the program has no icon for its windows");
        }
        self.read.push((side, icon));
        icon
    }
}

thread_local! {
    /// The icon of the windows of this thread.
    static ICON: RefCell<ProgramIcon> = const {
        RefCell::new(ProgramIcon { executable: ptr::null_mut(), read: Vec::new() })
    };
}

/// The icon as the system draws it at `scaling` for `kind`: [`ICON_SMALL`]
/// or [`ICON_BIG`].
fn icon_for(kind: u32, scaling: u32) -> HICON {
    let metric = if kind == ICON_SMALL {
        SM_CXSMICON
    } else {
        SM_CXICON
    };
    // SAFETY: the call takes two numbers and returns one.
    let side = unsafe { GetSystemMetricsForDpi(metric, scaling) };
    ICON.with_borrow_mut(|icon| icon.at(side))
}

/// The procedure in front of the one of each window: it gives the window the
/// icon of the program where the toolkit would leave it none. A change of the
/// window's scaling always brings that icon back, in the new size, even where
/// the window was given another one since. Everything else is passed on.
unsafe extern "system" fn with_icon(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let mut given = lparam;
    if message == WM_SETICON && lparam == 0 {
        // SAFETY: the handle the system gave this procedure.
        let scaling = unsafe { GetDpiForWindow(window) };
        given = icon_for(wparam as u32, scaling) as LPARAM;
    }
    if message == WM_NCDESTROY {
        // SAFETY: the last message of a window; the procedure and the
        // number are the ones `window_is_made` put on this window.
        unsafe { RemoveWindowSubclass(window, Some(with_icon), ICON_SUBCLASS) };
    }
    // SAFETY: the message is passed on to the window's own procedure with
    // the values the system gave this one, or with an icon that lives as
    // long as the program.
    let answer = unsafe { DefSubclassProc(window, message, wparam, given) };
    if message == WM_DPICHANGED {
        for kind in [ICON_SMALL, ICON_BIG] {
            // SAFETY: the handle the system gave this procedure, on the
            // thread of the window; the message holds two numbers.
            unsafe { SendMessageW(window, WM_SETICON, kind as WPARAM, 0) };
        }
    }
    answer
}

/// The executable of this process.
fn this_program() -> HMODULE {
    // SAFETY: without a name the call answers with the module the process
    // was started from, which is never unloaded.
    unsafe { GetModuleHandleW(ptr::null()) }
}

/// The hook of [`give_to_windows`]. The system calls it on the hooked thread
/// while it makes one of that thread's windows.
unsafe extern "system" fn window_is_made(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HCBT_CREATEWND as i32 {
        // SAFETY: for `HCBT_CREATEWND` the second parameter points to a
        // `CBT_CREATEWNDW` the system holds for the length of the call,
        // and its `lpcs` to the parameters of the window being made; null
        // pointers give `None`. They are only read.
        let asked = unsafe {
            (lparam as *const CBT_CREATEWNDW)
                .as_ref()
                .and_then(|made| made.lpcs.as_ref())
        };
        // A dialog of the system is made by a library of the system.
        if let Some(asked) = asked
            && asked.hInstance == this_program()
            && asked.style as u32 & WS_CHILD == 0
        {
            // SAFETY: the first parameter is the handle of the new window,
            // which is of this thread and has its procedure already. The
            // one put in front is a function of this module, which lives as
            // long as the program.
            unsafe { SetWindowSubclass(wparam as HWND, Some(with_icon), ICON_SUBCLASS, 0) };
        }
    }
    // SAFETY: the values are passed on as the system gave them, which a
    // hook procedure owes the next one; the first argument is ignored.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

/// Gives every window the calling thread opens from now on the icon of this
/// program. Call it once, before the first window. A program without one is
/// left as it is, which the log says. Returns whether the windows get it.
pub fn give_to_windows() -> bool {
    // SAFETY: the module the process was started from stays loaded.
    unsafe { give_to_windows_from(this_program()) }
}

/// [`give_to_windows`] with the icon of another executable, for a test,
/// whose own has none.
///
/// # Safety
///
/// `executable` is null or a module that stays loaded for as long as the
/// program runs.
pub unsafe fn give_to_windows_from(executable: HMODULE) -> bool {
    ICON.set(ProgramIcon {
        executable,
        read: Vec::new(),
    });
    // SAFETY: the call has no precondition.
    let scaling = unsafe { GetDpiForSystem() };
    if icon_for(ICON_SMALL, scaling).is_null() {
        return false;
    }
    // SAFETY: the procedure is a function of this module, which lives as
    // long as the program; a null module with the id of a thread of this
    // process is the documented form of a hook on that one thread. The
    // system removes it with the thread.
    let hook = unsafe {
        SetWindowsHookExW(
            WH_CBT,
            Some(window_is_made),
            ptr::null_mut(),
            GetCurrentThreadId(),
        )
    };
    if hook.is_null() {
        let error = std::io::Error::last_os_error();
        tracing::warn!(%error, "the windows have no icon");
    }
    !hook.is_null()
}

#[cfg(test)]
mod tests {
    use super::{ICON, give_to_windows};

    /// This program is a test and has no resources, like an example.
    #[test]
    fn a_program_without_an_icon_is_left_as_it_is() {
        assert!(!give_to_windows());
        let read = ICON.with_borrow(|icon| icon.read.clone());
        assert!(
            matches!(read[..], [(_, none)] if none.is_null()),
            "tried once"
        );
    }
}
