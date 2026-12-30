//! What the servers of the tests say goes through here: like the host they wait
//! when the system has no memory left for the network.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// macOS takes a piece of this length whole or not at all. Of a longer one it
/// may take a part and then tell only that it was short.
const WHOLE: usize = 2048;

/// "No buffer space available" on macOS, which answered it here.
const NO_BUFFERS: i32 = 55;

fn is_short(error: &io::Error) -> bool {
    error.raw_os_error() == Some(NO_BUFFERS) || error.kind() == io::ErrorKind::OutOfMemory
}

/// A connection that waits.
pub struct Patient(pub TcpStream);

impl Read for Patient {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.0.read(bytes)
    }
}

impl Write for Patient {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if cfg!(not(target_vendor = "apple")) {
            return self.0.write(bytes);
        }
        let piece = &bytes[..bytes.len().min(WHOLE)];
        loop {
            match self.0.write(piece) {
                Err(error) if is_short(&error) => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                written => return written,
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
