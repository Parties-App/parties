//! Servers that stay until the other side is gone, and remember how it went.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How a request ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ending {
    /// The letters of its body.
    pub letters: usize,
    /// The end of the body came.
    pub is_whole: bool,
    /// What came behind it, when that was not a good end.
    pub failure: Option<io::ErrorKind>,
}

/// Those that are over, by the name each was given.
#[derive(Clone, Default)]
pub struct Endings(Arc<Mutex<HashMap<String, Ending>>>);

impl Endings {
    /// Waits until this one is over.
    pub async fn of(&self, name: &str) -> Ending {
        loop {
            if let Some(ending) = self.0.lock().expect("the endings").remove(name) {
                return ending;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// Serves `/heed/<how>/<name>`, whose head was read.
    pub fn heed(&self, stream: &mut (impl Read + Write), raw: &TcpStream, path: &str) {
        let (how, name) = path.split_once('/').expect("how, and a name");
        let mut heard = Heard::default();
        let failure = heed(stream, raw, how, &mut heard).err();
        let ending = Ending {
            letters: heard.letters,
            is_whole: heard.is_whole(),
            failure: failure.map(|error| error.kind()),
        };
        let mut endings = self.0.lock().expect("the endings");
        endings.insert(name.to_owned(), ending);
    }
}

/// What came of a body in pieces.
#[derive(Default)]
struct Heard {
    letters: usize,
    end: [u8; 5],
}

impl Heard {
    fn is_whole(&self) -> bool {
        self.end == *b"0\r\n\r\n"
    }

    /// Reads a little. Whether that was not the end.
    fn read(&mut self, stream: &mut impl Read) -> io::Result<bool> {
        let mut bytes = [0; 2000];
        let read = stream.read(&mut bytes)?;
        for byte in &bytes[..read] {
            self.letters += usize::from(*byte == b'x');
            self.end.rotate_left(1);
            self.end[4] = *byte;
        }
        Ok(read > 0)
    }
}

fn heed(
    stream: &mut (impl Read + Write),
    raw: &TcpStream,
    how: &str,
    heard: &mut Heard,
) -> io::Result<()> {
    let closes = if how == "closing" {
        "connection: close\r\n"
    } else {
        ""
    };
    let answer = format!("HTTP/1.1 200 OK\r\n{closes}content-length: 5\r\n\r\nhello");
    if how == "last" {
        while !heard.is_whole() && heard.read(stream)? {}
    }
    if how != "never" {
        stream.write_all(answer.as_bytes())?;
        stream.flush()?;
    }
    if how == "half" {
        raw.shutdown(Shutdown::Write)?;
    }
    while heard.read(stream)? {
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}
