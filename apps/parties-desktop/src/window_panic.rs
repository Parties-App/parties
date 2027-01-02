//! A panic of the window's thread, which is the end of the client.

/// What a program ends with whose first thread panicked.
const PANICKED: i32 = 101;

/// Ends the process where the panic of the thread that holds it arrives,
/// without a word to the rest of the client.
///
/// Without it the panic would take the client apart on its way out, and the
/// engine that is dropped then takes the notes about the pages of plugins
/// away (`docs/architecture/21-plugins.md` section 4.4): a page that made the
/// window panic would do so again at every start, and nobody would be asked.
/// The log and the report of the crash are written before this, by the hooks
/// of the panic.
#[derive(Debug, Default)]
#[must_use = "it watches for as long as it is held"]
pub struct EndsAtPanic(());

impl Drop for EndsAtPanic {
    fn drop(&mut self) {
        if std::thread::panicking() {
            std::process::exit(PANICKED);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::process::Command;

    use super::*;

    /// Says to the process that it is the one that panics: where it would
    /// leave a file.
    const WRITES: &str = "PARTIES_TEST_WINDOW_PANIC";

    /// Leaves a file when it is dropped, as the engine takes its notes away.
    struct Ordered(PathBuf);

    impl Drop for Ordered {
        fn drop(&mut self) {
            std::fs::write(&self.0, b"dropped").expect("written");
        }
    }

    #[test]
    fn a_panic_drops_nothing_of_the_client() {
        if let Some(file) = std::env::var_os(WRITES) {
            let _client = Ordered(file.into());
            let _ends = EndsAtPanic::default();
            panic!("a page of a plugin did this");
        }
        let dir = tempfile::tempdir().expect("a directory");
        let file = dir.path().join("dropped");
        let test = "window_panic::tests::a_panic_drops_nothing_of_the_client";
        let ended = Command::new(std::env::current_exe().expect("this program is a file"))
            .args(["--exact", test])
            .env(WRITES, &file)
            .output()
            .expect("it starts");
        // The harness would say the same of a test that only failed.
        assert_eq!(ended.status.code(), Some(PANICKED));
        assert!(!file.exists(), "the client was taken apart");
    }

    #[test]
    fn an_end_without_a_panic_goes_on() {
        drop(EndsAtPanic::default());
    }
}
