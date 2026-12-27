//! The real GNOME Keyring, started and killed by a test.

use std::io::Write as _;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use secret_service::EncryptionType;
use secret_service::blocking::SecretService;

/// A GNOME Keyring that is unlocked, until this is dropped.
pub struct GnomeKeyring(Child);

impl GnomeKeyring {
    pub fn start() -> Self {
        let mut keyring = Command::new("gnome-keyring-daemon")
            .args(["--foreground", "--unlock", "--components=secrets"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("GNOME Keyring is installed");
        let mut password = keyring.stdin.take().expect("a pipe");
        password.write_all(b"a password").expect("written");
        drop(password);
        let started = Instant::now();
        while SecretService::connect(EncryptionType::Dh).is_err() {
            assert!(started.elapsed() < Duration::from_secs(10), "not there");
            std::thread::sleep(Duration::from_millis(20));
        }
        Self(keyring)
    }

    /// Makes it stop where it is: it answers nothing until it goes on.
    pub fn freeze(&self) {
        self.signal("-STOP");
    }

    pub fn go_on(&self) {
        self.signal("-CONT");
    }

    /// Ends it, frozen or not.
    pub fn kill(&self) {
        self.signal("-KILL");
    }

    fn signal(&self, signal: &str) {
        let sent = Command::new("kill")
            .args([signal, &self.0.id().to_string()])
            .status();
        assert!(sent.expect("started").success(), "{signal}");
    }
}

impl Drop for GnomeKeyring {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
