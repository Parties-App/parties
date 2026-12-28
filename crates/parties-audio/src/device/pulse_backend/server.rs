//! The sound server: where it listens, and a connection to it on which nothing
//! is waited for without an end.

use core::pin::pin;
use core::task::{Context, Poll, Waker};
use core::time::Duration;
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::task::Wake;
use std::thread::{self, Thread};
use std::time::Instant;

use pulseaudio::protocol::{ProtocolError, PulseError};
use pulseaudio::{Client, ClientError};
use socket2::{Domain, SockAddr, Socket, Type};

use crate::device::DeviceError;

/// How long the server has for one thing that is wanted of it: a list, an open
/// stream, a start or a stop, with the greeting before it. A Bluetooth headset
/// may need a good second to open; a server that hangs must not hold the thread
/// of the devices for good, nor the end of the client, which waits for that
/// thread.
pub(super) const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);

/// When the time for something that is wanted now is over.
pub(super) fn deadline() -> Instant {
    Instant::now() + ANSWER_TIMEOUT
}

/// Where the server of the user listens, from the environment as `libpulse`
/// reads it, whether anybody listens there or not. A server on another
/// machine is none to us.
pub(super) fn socket(variable: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |name| variable(name).filter(|value| !value.is_empty());
    if let Some(servers) = set("PULSE_SERVER") {
        return servers.split_whitespace().find_map(|server| {
            // `{…}` names the machine an address is for.
            let address = server
                .strip_prefix('{')
                .and_then(|rest| rest.split_once('}'))
                .map_or(server, |(_, address)| address);
            let path = address.strip_prefix("unix:").unwrap_or(address);
            path.starts_with('/').then(|| PathBuf::from(path))
        });
    }
    if let Some(directory) = set("PULSE_RUNTIME_PATH") {
        return Some(Path::new(&directory).join("native"));
    }
    set("XDG_RUNTIME_DIR").map(|directory| Path::new(&directory).join("pulse/native"))
}

/// How long the cookie of a server is.
const COOKIE_BYTES: usize = 256;

/// Where the cookie of the server may lie that shows whose user we are, the
/// likeliest first, from the environment as `libpulse` reads it. The server
/// may have been started without `XDG_CONFIG_HOME`, so the usual place is
/// looked at too. `pulseaudio` looks for one itself, but not where that
/// variable says.
pub(super) fn cookies(variable: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let set = |name| {
        let value = variable(name).filter(|value| !value.is_empty());
        value.map(PathBuf::from)
    };
    let home = set("HOME");
    let in_home = |path: &str| home.as_ref().map(|home| home.join(path));
    let places = [
        set("PULSE_COOKIE"),
        set("XDG_CONFIG_HOME").map(|config| config.join("pulse/cookie")),
        in_home(".config/pulse/cookie"),
        in_home(".pulse-cookie"),
    ];
    places.into_iter().flatten().collect()
}

/// The cookies there are, and a blank one of the same length as the last:
/// PipeWire keeps none and lets everybody in, but refuses a greeting whose
/// cookie has another length.
pub(super) fn read_cookies(places: Vec<PathBuf>) -> Vec<Vec<u8>> {
    let read = |path| std::fs::read(path).ok();
    let found = places.into_iter().filter_map(read);
    found
        .filter(|cookie| cookie.len() == COOKIE_BYTES)
        .chain([vec![0; COOKIE_BYTES]])
        .collect()
}

/// Wakes the thread that waits for an answer.
struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Waits for an answer, until `deadline` at most.
pub(super) fn wait<T>(
    request: impl Future<Output = Result<T, ClientError>>,
    deadline: Instant,
) -> Result<T, DeviceError> {
    let mut request = pin!(request);
    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    loop {
        if let Poll::Ready(answer) = request.as_mut().poll(&mut Context::from_waker(&waker)) {
            return answer.map_err(|error| device_error(&error));
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(DeviceError::NoServer);
        }
        thread::park_timeout(left);
    }
}

/// Whether the server does not know us by the cookie it was shown.
const fn is_refusal(error: &ClientError) -> bool {
    matches!(
        error,
        ClientError::Protocol(ProtocolError::ServerError(PulseError::AccessDenied))
    )
}

/// Why the server did not do what it was asked. That it refused us is no
/// [`DeviceError::NotAllowed`]: no setting for the privacy of a user is behind
/// it, which is where that one sends them.
fn device_error(error: &ClientError) -> DeviceError {
    match error {
        ClientError::ServerUnavailable
        | ClientError::Io(_)
        | ClientError::Disconnected
        | ClientError::Protocol(ProtocolError::Io(_)) => DeviceError::NoServer,
        // What it says itself is "Protocol error" and no more.
        ClientError::Protocol(reason) => DeviceError::Backend(reason.to_string()),
        other => DeviceError::Backend(other.to_string()),
    }
}

/// Connects to whoever listens at `path`, or fails at once. A connection that
/// blocks waits without an end for a server that hangs, as soon as the few
/// places in its queue are taken (`PulseAudio` has five): then nobody answers.
fn connect(path: &Path) -> std::io::Result<UnixStream> {
    let socket = Socket::new(Domain::UNIX, Type::STREAM, None)?;
    socket.set_nonblocking(true)?;
    socket.connect(&SockAddr::unix(path)?)?;
    // The greeting is spoken on a socket that blocks.
    socket.set_nonblocking(false)?;
    Ok(UnixStream::from(OwnedFd::from(socket)))
}

/// A connection to the server, with a thread of its own (`pulseaudio`'s).
/// Dropped, it is closed: the thread ends, and so does what the server had
/// for it.
pub(super) struct Connection {
    client: Client,
    /// The same socket. `pulseaudio` closes its own only when the server
    /// says something after the last handle went.
    socket: UnixStream,
}

impl Connection {
    pub(super) fn open(path: &Path, deadline: Instant) -> Result<Self, DeviceError> {
        let places = cookies(|name| std::env::var(name).ok());
        Self::open_with(path, read_cookies(places), deadline)
    }

    /// Greets the server with one cookie after the other until it lets us
    /// in. The first need not be its own: a program that was started with
    /// another environment than the server leaves one of its making.
    pub(super) fn open_with(
        path: &Path,
        cookies: Vec<Vec<u8>>,
        deadline: Instant,
    ) -> Result<Self, DeviceError> {
        let mut refusal = ClientError::ServerUnavailable;
        for cookie in cookies {
            match Self::greet(path, cookie, deadline) {
                Err(error) if is_refusal(&error) => refusal = error,
                answer => return answer.map_err(|error| device_error(&error)),
            }
        }
        Err(device_error(&refusal))
    }

    /// `pulseaudio` greets on the thread that asks and has no limit for it. A
    /// limit of the socket would be one for each read, and a server that
    /// sends a byte now and then would never reach it. So the greeting has a
    /// thread, which ends with the socket when the time is over.
    fn greet(path: &Path, cookie: Vec<u8>, deadline: Instant) -> Result<Self, ClientError> {
        let socket = connect(path)?;
        let theirs = socket.try_clone()?;
        let (answer, greeted) = sync_channel(1);
        thread::Builder::new()
            .name("sound-greeting".to_owned())
            .spawn(move || {
                // Nobody takes one that comes too late.
                let _ = answer.send(Client::new_unix(c"Parties", theirs, Some(cookie)));
            })?;
        let left = deadline.saturating_duration_since(Instant::now());
        let Ok(client) = greeted.recv_timeout(left) else {
            let _ = socket.shutdown(Shutdown::Both);
            return Err(ClientError::ServerUnavailable);
        };
        Ok(Self {
            client: client?,
            socket,
        })
    }

    pub(super) const fn client(&self) -> &Client {
        &self.client
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // One the server closed already is closed.
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}
