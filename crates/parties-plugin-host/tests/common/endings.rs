//! Servers that stay until the other side is gone, and remember how it went.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use socket2::{Domain, SockRef, Socket, TcpKeepalive, Type};

use super::FOREVER;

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

/// How far a request is.
struct Going {
    /// The side of the host.
    host: SocketAddr,
    letters: usize,
    since: Instant,
}

/// The requests by the name each was given.
#[derive(Clone, Default)]
pub struct Endings {
    over: Arc<Mutex<HashMap<String, Ending>>>,
    going: Arc<Mutex<HashMap<String, Going>>>,
}

impl Endings {
    /// Waits until this one is over.
    pub async fn of(&self, name: &str) -> Ending {
        let start = Instant::now();
        while start.elapsed() < FOREVER {
            if let Some(ending) = self.over.lock().expect("the endings").remove(name) {
                return ending;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("{name} is not over: {}", self.going(name));
    }

    /// How far this one is, and whether it is the host that has not let go.
    pub fn going(&self, name: &str) -> String {
        let going = self.going.lock().expect("the requests");
        let Some(going) = going.get(name) else {
            return "and never came".into();
        };
        // The address is free when no socket has it any more. A listener of the
        // standard library would share it with one, and Windows shares it with
        // everybody.
        let socket = Socket::new(Domain::for_address(going.host), Type::STREAM, None);
        let is_free = socket.is_ok_and(|socket| socket.bind(&going.host.into()).is_ok());
        let holder = match is_free {
            _ if cfg!(windows) => "nobody knows whether the host has let go",
            true => "the host has let go",
            false => "the host still has it",
        };
        format!(
            "{} letters came, the last {:?} ago, {holder}",
            going.letters,
            going.since.elapsed()
        )
    }

    fn goes(&self, name: &str, host: SocketAddr, letters: usize) {
        let since = Instant::now();
        let going = Going {
            host,
            letters,
            since,
        };
        let mut all = self.going.lock().expect("the requests");
        all.insert(name.to_owned(), going);
    }

    /// Serves `/heed/<how>/<name>`, whose head was read.
    pub fn heed(&self, stream: &mut (impl Read + Write), raw: &TcpStream, path: &str) {
        let (how, name) = path.split_once('/').expect("how, and a name");
        let mut heard = Heard::default();
        let host = raw.peer_addr();
        let heed = heed(stream, raw, how, &mut heard, |letters| {
            if let Ok(host) = host {
                self.goes(name, host, letters);
            }
        });
        let failure = heed.err();
        let ending = Ending {
            letters: heard.letters,
            is_whole: heard.is_whole(),
            failure: failure.map(|error| error.kind()),
        };
        let mut endings = self.over.lock().expect("the endings");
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

/// Has the system of this side ask when it hears nothing, as servers do.
///
/// macOS may lose the word that a connection was cut, inside of a machine: when
/// some of the bytes before it were not confirmed yet the system of the other
/// side asks once more, and gets no answer while the socket is being closed.
pub fn asks_when_quiet(stream: &TcpStream) -> io::Result<()> {
    let asks = TcpKeepalive::new().with_time(Duration::from_secs(1));
    SockRef::from(stream).set_tcp_keepalive(&asks)
}

fn heed(
    stream: &mut (impl Read + Write),
    raw: &TcpStream,
    how: &str,
    heard: &mut Heard,
    goes: impl Fn(usize),
) -> io::Result<()> {
    asks_when_quiet(raw)?;
    goes(0);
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
        goes(heard.letters);
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}
