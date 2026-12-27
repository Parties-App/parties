//! Hands an address or a folder to the program the desktop has for it,
//! through `xdg-open`.
//!
//! The toolkit has a way of its own for addresses. It cannot be used here:
//! it gives the browser the environment of this process, which knows of no
//! Wayland session ([`super::display`]).

use std::ffi::OsStr;
use std::io;
use std::process::{Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};

use super::display;
use crate::services::ServiceError;

/// The program of the desktops that opens a thing with the program for it.
const XDG_OPEN: &str = "xdg-open";

/// Opens `what`, an address with a scheme or the absolute path of a folder.
///
/// # Errors
///
/// When `xdg-open` cannot be started. What it says of its own is logged.
pub fn open(what: &OsStr) -> Result<(), ServiceError> {
    start(XDG_OPEN.as_ref(), what)
        .map(drop)
        .map_err(ServiceError::failed)
}

/// Starts `program` with `what`, and a thread that waits for its end: the
/// system keeps a process that ended until somebody asked for its outcome.
/// Most end at once; a browser that is started this way may stay for hours.
fn start(program: &OsStr, what: &OsStr) -> io::Result<JoinHandle<io::Result<ExitStatus>>> {
    let mut command = Command::new(program);
    let mut child = display::session_environment(&mut command)
        .arg(what)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    thread::Builder::new()
        .name("parties-opener".to_owned())
        .spawn(move || {
            let ended = child.wait();
            if let Ok(status) = &ended
                && !status.success()
            {
                tracing::warn!(%status, "the desktop did not open what it was given");
            }
            ended
        })
}

#[cfg(test)]
mod tests {
    use std::fs::read_to_string;
    use std::path::Path;

    use super::*;

    /// Makes the program `path` of the lines `script`. Another process writes
    /// it: a file this one has open for writing is open in whatever another
    /// test starts at that moment too, and cannot be run until that is gone.
    fn make_program(path: &Path, script: &str) {
        let made = Command::new("/bin/sh")
            .args(["-c", r#"printf %s "$1" > "$2" && chmod 700 "$2""#, "sh"])
            .arg(script)
            .arg(path)
            .status();
        assert!(made.expect("a shell").success());
    }

    #[test]
    fn a_program_gets_what_to_open_and_leaves_nothing_behind() {
        let temp = tempfile::tempdir().expect("a directory");
        let (program, told) = (temp.path().join("opener"), temp.path().join("told"));
        for code in [0, 3] {
            let script = format!(
                "#!/bin/sh\nprintf '%s|%s' \"$#\" \"$1\" > '{}'\nexit {code}\n",
                told.display()
            );
            make_program(&program, &script);
            let what = OsStr::new("https://example.org/a b?c='d'&e=$f");
            let waiting = start(program.as_os_str(), what).expect("started");
            let ended = waiting.join().expect("no panic").expect("waited for");
            assert_eq!(ended.code(), Some(code));
            assert_eq!(
                read_to_string(&told).expect("told"),
                format!("1|{}", what.display())
            );
        }
    }

    #[test]
    fn a_desktop_without_the_program_is_an_error() {
        let missing = Path::new("/nowhere/xdg-open");
        assert!(start(missing.as_os_str(), OsStr::new("/")).is_err());
    }
}
