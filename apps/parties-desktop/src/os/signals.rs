//! The signals that ask a program of Unix to end: `SIGTERM` of the system that
//! shuts down or of whoever wants it, `SIGHUP` of a terminal or a session that
//! goes, and `SIGINT`, which is Ctrl-C.
//!
//! By themselves they end the process at once, as a crash would. From
//! [`watch`] on they are the user's "Quit". `SIGKILL` is not among them:
//! nobody hears of it.
//!
//! One that is ignored when the client starts stays ignored: `nohup` starts a
//! program that outlives its terminal. Only Linux says which those are without
//! `unsafe`; on macOS the client ends with its terminal.

use core::future::poll_fn;
use core::task::Poll;
use std::io;
use std::time::{Duration, Instant};

use tokio::runtime::Handle;
use tokio::signal::unix::{Signal, SignalKind, signal};

/// What a program ends with that a signal ended, as a shell says it: this,
/// and the number of the signal.
const BY_SIGNAL: i32 = 128;

/// What they are: `SIGTERM`, `SIGHUP` and `SIGINT`.
const ENDS_IT: [SignalKind; 3] = [
    SignalKind::terminate(),
    SignalKind::hangup(),
    SignalKind::interrupt(),
];

/// How the client ends when it is asked to.
#[derive(Clone, Copy, Debug)]
pub struct Ends<F> {
    /// Ends it, and waits for nothing. Called once.
    pub quit: F,
    /// How long it is left to it. A signal after that ends the process at
    /// once, so that Ctrl-C still ends a client that hangs. One before it says
    /// nothing new: a session that ends can send `SIGTERM` and `SIGHUP`
    /// together.
    pub patience: Duration,
}

/// Listens to the signals on `runtime`, for as long as it lives.
///
/// # Errors
///
/// What the system says of it. A signal that was not taken yet then ends the
/// process as before.
pub fn watch<F: FnOnce() + Send + 'static>(runtime: &Handle, ends: Ends<F>) -> io::Result<()> {
    let _runtime = runtime.enter();
    let ignored = ignored();
    let heard = ENDS_IT
        .into_iter()
        .filter(|kind| !names(ignored, *kind))
        .map(|kind| Ok((kind, signal(kind)?)))
        .collect::<io::Result<_>>()?;
    runtime.spawn(listen(heard, ends));
    Ok(())
}

/// The signals this process ignores, a bit for each.
fn ignored() -> u64 {
    #[cfg(target_os = "linux")]
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        return ignored_in(&status);
    }
    0
}

/// The same from the text Linux has about a process (proc_pid_status(5)).
#[cfg(any(test, target_os = "linux"))]
fn ignored_in(status: &str) -> u64 {
    let mut lines = status.lines();
    let mask = lines.find_map(|line| line.strip_prefix("SigIgn:"));
    mask.and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
        .unwrap_or_default()
}

/// Whether the signal is among these. The first bit is signal 1.
fn names(signals: u64, kind: SignalKind) -> bool {
    let bit = u32::try_from(kind.as_raw_value() - 1).ok();
    bit.and_then(|bit| signals.checked_shr(bit))
        .is_some_and(|signals| signals & 1 == 1)
}

/// The next of the signals, by its number.
async fn next(heard: &mut [(SignalKind, Signal)]) -> i32 {
    poll_fn(|context| {
        let came = heard.iter_mut().find_map(|(kind, signal)| {
            let has_come = signal.poll_recv(context).is_ready();
            has_come.then(|| kind.as_raw_value())
        });
        came.map_or(Poll::Pending, Poll::Ready)
    })
    .await
}

async fn listen<F: FnOnce()>(mut heard: Vec<(SignalKind, Signal)>, ends: Ends<F>) {
    let first = next(&mut heard).await;
    tracing::info!(signal = first, "the client is asked to end");
    let began = Instant::now();
    (ends.quit)();
    loop {
        let again = next(&mut heard).await;
        if began.elapsed() >= ends.patience {
            tracing::warn!(signal = again, "the client did not end in time");
            std::process::exit(BY_SIGNAL + again);
        }
    }
}

/// A process of its own is sent each signal: this program, started again for
/// one test.
#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::process::ExitStatusExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, ExitStatus, Stdio};

    use super::*;

    /// Says to the process that it is the one that is asked to end: where it
    /// writes that it was.
    const WRITES: &str = "PARTIES_TEST_SIGNALS";
    const THERE: &str = "it listens";

    /// How long the process is given for its end.
    const PATIENCE: Duration = Duration::from_secs(2);
    /// Longer than any step takes.
    const STEP: Duration = Duration::from_secs(20);

    /// A client that listens until its end. `ends_in`: how long that takes.
    fn is_client(ends_in: Duration) {
        let Some(file) = std::env::var_os(WRITES).map(PathBuf::from) else {
            return;
        };
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let (tells, told) = std::sync::mpsc::channel();
        let ends = Ends {
            quit: move || {
                std::fs::write(&file, b"quit").expect("written");
                tells.send(()).expect("somebody listens");
            },
            patience: PATIENCE,
        };
        watch(runtime.handle(), ends).expect("the signals");
        println!("\n{THERE}");
        told.recv_timeout(STEP).expect("a signal");
        std::thread::sleep(ends_in);
        std::process::exit(0);
    }

    struct Started {
        process: Child,
        quit: PathBuf,
        _dir: tempfile::TempDir,
    }

    impl Started {
        /// Starts `test` as a client, and waits until it listens.
        fn of(test: &str) -> Self {
            let dir = tempfile::tempdir().expect("a directory");
            let quit = dir.path().join("quit");
            let mut process = Command::new(std::env::current_exe().expect("a program"))
                .args([
                    "--exact",
                    "--nocapture",
                    &format!("os::signals::tests::{test}"),
                ])
                .env(WRITES, &quit)
                .stdout(Stdio::piped())
                .spawn()
                .expect("it starts");
            let says = BufReader::new(process.stdout.take().expect("piped"));
            let listens = says.lines().map_while(Result::ok).any(|line| line == THERE);
            assert!(listens, "it never listened");
            Self {
                process,
                quit,
                _dir: dir,
            }
        }

        fn gets(&self, signal: &str) {
            let sent = Command::new("kill")
                .args([&format!("-{signal}"), &self.process.id().to_string()])
                .status();
            assert!(sent.expect("kill is there").success());
        }

        fn ends(&mut self) -> ExitStatus {
            let began = Instant::now();
            loop {
                if let Some(status) = self.process.try_wait().expect("a process") {
                    return status;
                }
                assert!(began.elapsed() < STEP, "it goes on");
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        fn has_quit(&self) -> bool {
            Path::new(&self.quit).exists()
        }
    }

    impl Drop for Started {
        fn drop(&mut self) {
            let _ = self.process.kill();
            let _ = self.process.wait();
        }
    }

    /// Those this process ignores are left out, for what it starts ignores them
    /// as well: a run in the background may ignore `SIGINT`.
    #[test]
    fn each_signal_is_the_users_quit() {
        is_client(Duration::ZERO);
        let ignored = ignored();
        for (kind, signal) in ENDS_IT.into_iter().zip(["TERM", "HUP", "INT"]) {
            if names(ignored, kind) {
                println!("SIG{signal} is ignored here, and was not tried");
                continue;
            }
            let mut client = Started::of("each_signal_is_the_users_quit");
            client.gets(signal);
            assert_eq!(client.ends().code(), Some(0), "{signal}");
            assert!(client.has_quit(), "{signal}");
        }
    }

    /// Nobody wants such an end, or nobody can hear that they do.
    #[test]
    fn a_client_that_is_killed_says_nothing() {
        is_client(Duration::ZERO);
        let mut client = Started::of("a_client_that_is_killed_says_nothing");
        client.gets("KILL");
        assert_eq!(client.ends().signal(), Some(9));
        assert!(!client.has_quit());
    }

    /// Two at once are one wish. Later they say that it hangs.
    #[test]
    fn a_client_that_hangs_is_ended_by_the_next_signal() {
        is_client(STEP);
        let mut client = Started::of("a_client_that_hangs_is_ended_by_the_next_signal");
        client.gets("TERM");
        client.gets("HUP");
        // The client counts from when it heard, which may be a while later.
        std::thread::sleep(PATIENCE + Duration::from_secs(1));
        assert!(client.process.try_wait().expect("a process").is_none());
        assert!(client.has_quit());
        client.gets("TERM");
        assert_eq!(client.ends().code(), Some(BY_SIGNAL + 15));
    }

    #[test]
    fn what_is_ignored_stands_in_the_status_of_the_process() {
        // SIGHUP and SIGPIPE.
        let ignored =
            ignored_in("Name:\tparties\nSigBlk:\t00000000ffffffff\nSigIgn:\t0000000000001001\n");
        assert!(names(ignored, SignalKind::hangup()));
        assert!(names(ignored, SignalKind::pipe()));
        assert!(!names(ignored, SignalKind::terminate()));
        assert!(!names(ignored, SignalKind::interrupt()));
        for nothing in ["", "SigIgn:", "SigIgn:\tsome"] {
            assert_eq!(ignored_in(nothing), 0);
        }
    }

    /// A program of Rust ignores `SIGPIPE` by itself.
    #[cfg(target_os = "linux")]
    #[test]
    fn linux_says_what_this_process_ignores() {
        assert!(names(ignored(), SignalKind::pipe()));
        assert!(!names(ignored(), SignalKind::terminate()));
    }
}
