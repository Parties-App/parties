//! The windows of popped-out streams, each kept in the proportions of its
//! picture while the user drags an edge of it.
//!
//! lurq has no resize that keeps them. The procedure of the window is given a
//! second one in front that answers the system's question about the new size
//! ([`shaped`], with the arithmetic of `parties_ui`). What each window is held
//! to is its own ([`HELD`]), and goes with it.

use std::cell::RefCell;
use std::collections::HashMap;

use parties_ui::model::{Edge, PopOutPlace, Proportions};
use parties_ui::window::NativeWindow;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowRect, WM_NCDESTROY, WM_SIZING, WMSZ_BOTTOM, WMSZ_BOTTOMLEFT,
    WMSZ_BOTTOMRIGHT, WMSZ_LEFT, WMSZ_RIGHT, WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT,
};

/// What a drag of an edge of the stream's window is held to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shape {
    proportions: Proportions,
    /// The narrowest and the widest the picture gets, in pixels.
    widths: (u32, u32),
}

thread_local! {
    /// The windows that are held, each in its own shape, on the thread that
    /// owns them. One is here from [`hold_shape`] until the system takes it
    /// down: the number of a window that is gone may be another's later.
    static HELD: RefCell<HashMap<NativeWindow, Shape>> = RefCell::default();
}

/// The number `keep_shape` is known by among the procedures of a window.
const SHAPE_SUBCLASS: usize = 0x5041_5254;

/// The edge of a window a `WM_SIZING` is about, from its first parameter.
fn edge_of(wparam: WPARAM) -> Option<Edge> {
    match u32::try_from(wparam).ok()? {
        WMSZ_LEFT => Some(Edge::Left),
        WMSZ_RIGHT => Some(Edge::Right),
        WMSZ_TOP => Some(Edge::Top),
        WMSZ_BOTTOM => Some(Edge::Bottom),
        WMSZ_TOPLEFT => Some(Edge::TopLeft),
        WMSZ_TOPRIGHT => Some(Edge::TopRight),
        WMSZ_BOTTOMLEFT => Some(Edge::BottomLeft),
        WMSZ_BOTTOMRIGHT => Some(Edge::BottomRight),
        _ => None,
    }
}

/// What a drag of `edge` may make of a window: `asked` is the rectangle of
/// the whole window the drag asks for, `frame` how much wider and higher
/// the window is than what it draws. The answer has the picture in
/// `shape`, and the edges the drag does not hold where they were.
fn shaped(asked: RECT, frame: (i32, i32), edge: Edge, shape: Shape) -> RECT {
    let inner =
        |outer: i32, frame: i32| u32::try_from(outer.saturating_sub(frame).max(1)).unwrap_or(1);
    let picture = PopOutPlace {
        x: asked.left,
        y: asked.top,
        width: inner(asked.right.saturating_sub(asked.left), frame.0),
        height: inner(asked.bottom.saturating_sub(asked.top), frame.1),
    }
    .sized(edge, shape.proportions, shape.widths.0, shape.widths.1);
    let outer = |inner: u32, frame: i32| {
        i32::try_from(inner)
            .unwrap_or(i32::MAX)
            .saturating_add(frame)
    };
    let (wide, high) = (
        outer(picture.width, frame.0),
        outer(picture.height, frame.1),
    );
    // The frame is on the far side of a corner that stays: a window whose
    // left edge is dragged keeps its right one.
    let (left, top) = (
        if edge.moves_left() {
            asked.right.saturating_sub(wide)
        } else {
            asked.left
        },
        if edge.moves_top() {
            asked.bottom.saturating_sub(high)
        } else {
            asked.top
        },
    );
    RECT {
        left,
        top,
        right: left.saturating_add(wide),
        bottom: top.saturating_add(high),
    }
}

/// How much wider and higher `window` is than what it draws: its frame,
/// where it has one. Zero for a handle that is no window.
fn frame_of(window: HWND) -> (i32, i32) {
    let empty = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let (mut outer, mut inner) = (empty, empty);
    // SAFETY: each pointer is a valid place for one `RECT` for the length
    // of its call; a handle that is no longer a window makes the calls
    // fail, which is checked.
    let known = unsafe {
        GetWindowRect(window, &raw mut outer) != 0 && GetClientRect(window, &raw mut inner) != 0
    };
    if !known {
        return (0, 0);
    }
    let extra = |outer: i32, inner: i32| outer.saturating_sub(inner).max(0);
    (
        extra(outer.right - outer.left, inner.right - inner.left),
        extra(outer.bottom - outer.top, inner.bottom - inner.top),
    )
}

/// The procedure [`shape_window`] puts in front of the window's own: it
/// answers `WM_SIZING`, which the system sends while the user drags an
/// edge, with a rectangle in the proportions of the picture, and passes
/// everything on. Each window is asked for its own shape.
unsafe extern "system" fn keep_shape(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if message == WM_SIZING {
        // Copied out: nothing is borrowed while the window is asked for its
        // frame, which may bring this procedure another message.
        let shape = HELD.with_borrow(|held| held.get(&(window as NativeWindow)).copied());
        let asked = lparam as *mut RECT;
        if let (Some(shape), Some(edge), false) = (shape, edge_of(wparam), asked.is_null()) {
            let frame = frame_of(window);
            // SAFETY: for `WM_SIZING` the second parameter points to a
            // `RECT` the system holds for the length of the message and
            // lets the window change; it was checked not to be null, and
            // nothing else reads or writes it while this procedure runs.
            unsafe { *asked = shaped(*asked, frame, edge, shape) };
        }
    }
    if message == WM_NCDESTROY {
        HELD.with_borrow_mut(|held| held.remove(&(window as NativeWindow)));
        // SAFETY: the last message of a window; the procedure and the
        // number are the ones `shape_window` installed on this window.
        unsafe { RemoveWindowSubclass(window, Some(keep_shape), SHAPE_SUBCLASS) };
    }
    // SAFETY: the message is passed on to the window's own procedure with
    // the values the system gave this one.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

/// Makes `window` keep its shape of [`HELD`] while an edge is dragged.
/// On the thread that owns the window: the system installs the procedure
/// for that thread only, and refuses otherwise. Installing it again
/// changes nothing.
fn shape_window(window: HWND) -> bool {
    // SAFETY: the procedure is a function of this module, which lives as
    // long as the program; a handle that is no window, or one of another
    // thread, makes the call fail, which is what is returned.
    unsafe { SetWindowSubclass(window, Some(keep_shape), SHAPE_SUBCLASS, 0) != 0 }
}

/// Holds the window of a popped-out stream in shape: a drag of one of its
/// edges is held to `proportions` and to a picture between `narrowest` and
/// `widest` pixels wide. Call it on the window's thread, and again when the
/// proportions change. Returns whether the window is held; the others that are
/// held go on as they were.
pub fn hold_shape(
    window: NativeWindow,
    proportions: Proportions,
    narrowest: u32,
    widest: u32,
) -> bool {
    // The procedure is what takes the shape away again: without it there is
    // none.
    if !shape_window(window as HWND) {
        return false;
    }
    let shape = Shape {
        proportions,
        widths: (narrowest, widest),
    };
    HELD.with_borrow_mut(|held| held.insert(window, shape));
    true
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

    use super::super::unseen::Unseen;
    use super::*;

    const WIDE: Shape = Shape {
        proportions: Proportions::WIDE,
        widths: (PopOutPlace::MIN_WIDTH, PopOutPlace::MAX_WIDTH),
    };

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    fn sides(rect: RECT) -> (i32, i32, i32, i32) {
        (rect.left, rect.top, rect.right, rect.bottom)
    }

    #[test]
    fn a_drag_of_an_edge_is_answered_in_the_shape_of_the_picture() {
        // A window without a frame, 480 by 270 at (100, 100): the right
        // edge pulled out by 160.
        let asked = rect(100, 100, 740, 370);
        assert_eq!(
            sides(shaped(asked, (0, 0), Edge::Right, WIDE)),
            (100, 100, 740, 460)
        );
        // The left edge: the right one stays.
        let asked = rect(-60, 100, 580, 370);
        assert_eq!(
            sides(shaped(asked, (0, 0), Edge::Left, WIDE)),
            (-60, 100, 580, 460)
        );
        // The top left corner: the bottom right one stays.
        let asked = rect(-60, 40, 580, 370);
        assert_eq!(
            sides(shaped(asked, (0, 0), Edge::TopLeft, WIDE)),
            (-60, 10, 580, 370)
        );
        // The bottom edge decides by the height.
        let asked = rect(100, 100, 580, 460);
        assert_eq!(
            sides(shaped(asked, (0, 0), Edge::Bottom, WIDE)),
            (100, 100, 740, 460)
        );
        // A window with a frame of 16 by 39: the picture is what keeps
        // the shape, and the frame stays around it.
        let asked = rect(0, 0, 656, 309);
        let answer = shaped(asked, (16, 39), Edge::Right, WIDE);
        assert_eq!(sides(answer), (0, 0, 656, 399));
        assert!(WIDE.proportions.fits(
            (answer.right - answer.left - 16) as u32,
            (answer.bottom - answer.top - 39) as u32
        ));
        // Never narrower than the narrowest, whatever is asked, and no
        // rectangle of nonsense makes it panic.
        let narrow = shaped(rect(100, 100, 110, 110), (0, 0), Edge::Right, WIDE);
        assert_eq!(sides(narrow), (100, 100, 340, 235));
        let turned = shaped(rect(500, 500, 100, 100), (0, 0), Edge::Left, WIDE);
        assert_eq!(turned.right - turned.left, 240);
        let far = shaped(
            rect(i32::MIN, i32::MIN, i32::MAX, i32::MAX),
            (i32::MAX, i32::MAX),
            Edge::BottomRight,
            WIDE,
        );
        assert!(far.right >= far.left && far.bottom >= far.top);
    }

    #[test]
    fn the_edge_of_a_drag_is_read_from_what_the_system_says() {
        assert_eq!(edge_of(WMSZ_LEFT as usize), Some(Edge::Left));
        assert_eq!(edge_of(WMSZ_BOTTOM as usize), Some(Edge::Bottom));
        assert_eq!(edge_of(WMSZ_TOPLEFT as usize), Some(Edge::TopLeft));
        // Every edge the model knows has its number, and no other number
        // is one: 1 to 8.
        let known: Vec<Edge> = (0..32).filter_map(edge_of).collect();
        assert_eq!(known.len(), Edge::ALL.len());
        for edge in Edge::ALL {
            assert!(known.contains(&edge), "{edge:?}");
        }
        assert_eq!(edge_of(0), None);
        assert_eq!(edge_of(9), None);
        assert_eq!(edge_of(usize::MAX), None);
    }

    impl Unseen {
        /// Asks the window what a drag of `edge` may make of `asked`, as
        /// the system does while the user drags.
        fn sizing(&self, edge: u32, mut asked: RECT) -> RECT {
            // SAFETY: the window is this test's own and of this thread;
            // the pointer is to a `RECT` on this stack that lives past
            // the call, which is what `WM_SIZING` carries. The message is
            // delivered before the call returns.
            unsafe {
                SendMessageW(self.0, WM_SIZING, edge as usize, &raw mut asked as isize);
            }
            asked
        }
    }

    #[test]
    fn the_second_procedure_of_a_window_answers_the_systems_question() {
        let hold = |window: NativeWindow, proportions| {
            hold_shape(window, proportions, WIDE.widths.0, WIDE.widths.1)
        };
        let window = Unseen::new();
        let handle = window.handle();
        let asked = rect(100, 100, 740, 370);
        // Without the procedure the window leaves the rectangle alone.
        assert_eq!(sides(window.sizing(WMSZ_RIGHT, asked)), sides(asked));

        assert!(hold(handle, Proportions::WIDE));
        assert_eq!(
            sides(window.sizing(WMSZ_RIGHT, asked)),
            (100, 100, 740, 460)
        );
        assert_eq!(
            sides(window.sizing(WMSZ_LEFT, rect(-60, 100, 580, 370))),
            (-60, 100, 580, 460)
        );
        // A picture of 4 to 3 from here on; the procedure is there once,
        // however often it was asked for.
        assert!(hold(handle, Proportions::of(640, 480)));
        assert_eq!(
            sides(window.sizing(WMSZ_RIGHT, asked)),
            (100, 100, 740, 580)
        );
        // An edge the system never names changes nothing.
        assert_eq!(sides(window.sizing(0, asked)), sides(asked));
        // Dropped here: the window goes, and takes the procedure off
        // itself on its way.
        drop(window);
        // No window: nothing to install on.
        assert!(!hold(0, Proportions::WIDE));
    }

    fn held() -> usize {
        HELD.with_borrow(HashMap::len)
    }

    #[test]
    fn every_window_keeps_its_own_shape_whichever_was_held_last_or_is_gone() {
        let hold = |window: &Unseen, proportions| {
            let widths = WIDE.widths;
            hold_shape(window.handle(), proportions, widths.0, widths.1)
        };
        let (wide, standing, square) = (Unseen::new(), Unseen::new(), Unseen::new());
        assert!(hold(&wide, Proportions::WIDE));
        assert!(hold(&standing, Proportions::of(1080, 1920)));
        assert!(hold(&square, Proportions::of(500, 500)));
        assert_eq!(held(), 3);
        let height = |window: &Unseen| {
            let answer = window.sizing(WMSZ_RIGHT, rect(0, 0, 640, 100));
            assert_eq!(answer.right, 640);
            answer.bottom
        };
        assert_eq!([&wide, &standing, &square].map(height), [360, 1138, 640]);

        // The one in the middle closes, and the first shows another picture.
        drop(standing);
        assert_eq!(held(), 2);
        assert_eq!([&wide, &square].map(height), [360, 640]);
        assert!(hold(&wide, Proportions::of(640, 480)));
        assert_eq!([&wide, &square].map(height), [480, 640]);
        assert_eq!(held(), 2, "said again, it is the same window");
    }

    #[test]
    fn nothing_is_kept_of_windows_that_are_gone_however_many_there_were() {
        for _ in 0..200 {
            let windows = [Unseen::new(), Unseen::new()];
            for window in &windows {
                assert!(hold_shape(window.handle(), Proportions::WIDE, 240, 3840));
            }
            assert_eq!(held(), 2);
            let gone = windows[0].handle();
            drop(windows);
            assert_eq!(held(), 0);
            assert!(!hold_shape(gone, Proportions::WIDE, 240, 3840));
            assert_eq!(held(), 0, "what is not held is not noted");
        }
    }
}
