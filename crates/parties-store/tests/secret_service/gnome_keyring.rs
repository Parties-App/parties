//! The real GNOME Keyring, started and killed by a test.

use std::io::Write as _;
use std::process::{Child, Command, Stdio};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use secret_service::blocking::SecretService;
use secret_service::{EncryptionType, Error};
use tokio::runtime::Runtime;

/// Opens the keyring over a connection of its own, as another program would.
///
/// The calls are blocking ones, but the connection takes the runtime of the
/// thread that makes it, and there is none without one.
pub fn another_connection() -> Result<SecretService<'static>, Error> {
    static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| Runtime::new().expect("a runtime"));
    let _inside = RUNTIME.enter();
    SecretService::connect(EncryptionType::Dh)
}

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
        while another_connection().is_err() {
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
