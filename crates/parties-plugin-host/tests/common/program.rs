//! Programs a test starts and waits for. One that hangs is ended, and the test
//! fails with what the program said until then.

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Runs a program to its end: how it ended, and what it said of errors.
pub fn run(command: &mut Command, within: Duration) -> (ExitStatus, String) {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{command:?} does not start: {error}"));
    let mut says = child.stderr.take().expect("a pipe");
    let said = Arc::new(Mutex::new(Vec::new()));
    let hears = Arc::clone(&said);
    let hearing = std::thread::spawn(move || {
        let mut piece = [0; 4096];
        while let Ok(len @ 1..) = says.read(&mut piece) {
            hears.lock().expect("the words").extend(&piece[..len]);
        }
    });
    let begin = Instant::now();
    let is_done = loop {
        let has_ended = child.try_wait().expect("a state").is_some();
        // What it started may still have its words to say.
        if has_ended && hearing.is_finished() {
            break true;
        }
        if begin.elapsed() > within {
            let _ = child.kill();
            break false;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let end = child.wait().expect("a state");
    let said = said.lock().expect("the words");
    let said = String::from_utf8_lossy(&said).into_owned();
    assert!(
        is_done,
        "{command:?} was not done after {within:?} and was ended. It said:\n{said}"
    );
    (end, said)
}
