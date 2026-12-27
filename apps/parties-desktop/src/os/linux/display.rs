//! Which display server the window is made on: X11 wherever one answers,
//! which in a Wayland session is XWayland
//! (`docs/architecture/19-linux-client.md` section 4).
//!
//! winit takes Wayland as soon as `WAYLAND_DISPLAY` or `WAYLAND_SOCKET` is
//! set, whatever else there is (read in 0.30.13,
//! `platform_impl/linux/mod.rs`), and the toolkit offers no switch. So
//! [`prefer_x11`] takes the two out of the environment before anything reads
//! them, and keeps the first for the programs the client starts
//! ([`session_environment`]): a browser is to open under Wayland as ever.
//!
//! The other way was to start the program again without the variables, which
//! needs no `unsafe`. But every start would then be two, and the first would
//! have to tell the second what it took away, through a variable of ours that
//! each program started later would get too. Taking them out in one place,
//! while there is one thread, is less.

use std::ffi::OsString;
use std::process::Command;
use std::sync::OnceLock;

/// The display of the Wayland session.
const WAYLAND_DISPLAY: &str = "WAYLAND_DISPLAY";
/// A connection to a compositor that is open already, by its number.
const WAYLAND_SOCKET: &str = "WAYLAND_SOCKET";

/// What `WAYLAND_DISPLAY` was, once [`prefer_x11`] took it away.
static TAKEN: OnceLock<OsString> = OnceLock::new();

/// What [`prefer_x11`] decided.
static CHOICE: OnceLock<Choice> = OnceLock::new();

/// Which display server the window is made on, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    /// No Wayland session: winit takes X11 by itself, or finds nothing.
    X11,
    /// The X server of a Wayland session.
    XWayland,
    /// No X server answers in the Wayland session.
    WaylandAlone,
    /// An X server answers, but the environment could not be changed: another
    /// thread ran already, or the system did not say whether one does.
    WaylandAsThreadsRun,
}

impl Choice {
    /// Whether the window can be hidden and shown again: a client of a
    /// Wayland compositor cannot do that to its window.
    fn can_hide(self) -> bool {
        matches!(self, Self::X11 | Self::XWayland)
    }
}

/// Makes this process one that knows of no Wayland session, if an X server
/// answers. Otherwise nothing is changed, and the window is made under
/// Wayland. The same if another thread runs already: `main` calls this before
/// anything else. [`log_choice`] says later what came of it.
pub fn prefer_x11() {
    let choice = choose(|name| std::env::var_os(name), x_server_answers, threads);
    let _ = CHOICE.set(choice);
    if choice != Choice::XWayland {
        return;
    }
    if let Some(display) = std::env::var_os(WAYLAND_DISPLAY) {
        let _ = TAKEN.set(display);
    }
    #[expect(
        unsafe_code,
        reason = "the environment is changed here and nowhere else"
    )]
    // SAFETY: no other thread reads or writes the environment meanwhile:
    // this is the only one of the process, as was checked above.
    unsafe {
        std::env::remove_var(WAYLAND_DISPLAY);
        std::env::remove_var(WAYLAND_SOCKET);
    }
}

/// Writes into the log what [`prefer_x11`] decided, which it could not: it
/// runs before there is a log.
pub fn log_choice() {
    match CHOICE.get() {
        Some(Choice::X11) => tracing::info!("the window is made under X11"),
        Some(Choice::XWayland) => {
            tracing::info!("the window is made under X11, by the X server of the Wayland session");
        }
        Some(Choice::WaylandAlone) => tracing::warn!(
            "the window is made under Wayland, where it can be neither hidden nor placed: \
             no X server answers"
        ),
        Some(Choice::WaylandAsThreadsRun) => tracing::warn!(
            "the window is made under Wayland, where it can be neither hidden nor placed: \
             another thread ran before the environment could be changed"
        ),
        None => {}
    }
}

/// Whether the window can be hidden, as [`prefer_x11`] decided.
#[must_use]
pub fn window_can_hide() -> bool {
    CHOICE.get().copied().is_some_and(Choice::can_hide)
}

/// How many threads this process has; `None` if the system does not say.
fn threads() -> Option<usize> {
    Some(std::fs::read_dir("/proc/self/task").ok()?.count())
}

/// Chooses the display server from the environment. `answers` asks the X
/// server, which a `DISPLAY` that was left over does not have; `threads`
/// counts those of this process afterwards.
fn choose(
    env: impl Fn(&str) -> Option<OsString>,
    answers: impl FnOnce() -> bool,
    threads: impl FnOnce() -> Option<usize>,
) -> Choice {
    let is_set = |name| env(name).is_some_and(|value| !value.is_empty());
    if !is_set(WAYLAND_DISPLAY) && !is_set(WAYLAND_SOCKET) {
        Choice::X11
    } else if !is_set("DISPLAY") || !answers() {
        Choice::WaylandAlone
    } else if threads() != Some(1) {
        Choice::WaylandAsThreadsRun
    } else {
        Choice::XWayland
    }
}

/// Whether the X server of `DISPLAY` lets this client in.
fn x_server_answers() -> bool {
    x11rb::connect(None).is_ok()
}

/// Gives `command` the environment of the session, with what [`prefer_x11`]
/// took out of the one of this process. Not `WAYLAND_SOCKET`: that is one
/// connection, meant for this program, and the next to use it would break it.
pub(super) fn session_environment(command: &mut Command) -> &mut Command {
    with_display(command, TAKEN.get())
}

fn with_display<'a>(command: &'a mut Command, taken: Option<&OsString>) -> &'a mut Command {
    match taken {
        Some(display) => command.env(WAYLAND_DISPLAY, display),
        None => command,
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[test]
    fn x11_is_taken_in_a_wayland_session_with_an_x_server_that_answers() {
        // WAYLAND_DISPLAY, WAYLAND_SOCKET, DISPLAY, whether X answers.
        for (display, socket, x, answers, chosen) in [
            ("wayland-0", "", ":0", true, Choice::XWayland),
            ("", "7", ":0", true, Choice::XWayland),
            // Only Wayland is there, or what was left of an X server.
            ("wayland-0", "", "", true, Choice::WaylandAlone),
            ("wayland-0", "", ":0", false, Choice::WaylandAlone),
            // winit takes X11 by itself, and so nobody asks.
            ("", "", ":0", true, Choice::X11),
            ("", "", "", true, Choice::X11),
        ] {
            for empty in [None, Some(OsString::new())] {
                let env = |name: &str| {
                    let value = match name {
                        WAYLAND_DISPLAY => display,
                        WAYLAND_SOCKET => socket,
                        "DISPLAY" => x,
                        other => panic!("{other} was asked for"),
                    };
                    Some(OsString::from(value))
                        .filter(|value| !value.is_empty())
                        .or_else(|| empty.clone())
                };
                let is = |threads| choose(env, || answers, || threads);
                assert_eq!(is(Some(1)), chosen, "{display:?} {socket:?} {x:?}");
                // The environment is changed for XWayland alone, and never
                // beside another thread.
                for threads in [None, Some(2)] {
                    let kept = match chosen {
                        Choice::XWayland => Choice::WaylandAsThreadsRun,
                        other => other,
                    };
                    assert_eq!(is(threads), kept, "{display:?} {socket:?} {x:?}");
                }
            }
        }
    }

    #[test]
    fn a_window_under_wayland_cannot_hide() {
        assert!(Choice::X11.can_hide() && Choice::XWayland.can_hide());
        assert!(!Choice::WaylandAlone.can_hide());
        assert!(!Choice::WaylandAsThreadsRun.can_hide());
    }

    #[test]
    fn a_program_that_is_started_gets_what_was_taken_away() {
        let given = |taken: Option<OsString>| {
            let mut command = Command::new("anything");
            with_display(&mut command, taken.as_ref());
            command
                .get_envs()
                .map(|(name, value)| (name.to_owned(), value.map(OsStr::to_owned)))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            given(Some("wayland-0".into())),
            [(WAYLAND_DISPLAY.into(), Some("wayland-0".into()))]
        );
        assert!(given(None).is_empty());
    }
}
