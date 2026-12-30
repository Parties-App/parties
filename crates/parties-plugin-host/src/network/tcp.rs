//! TCP. A connection takes its place before there is a socket, and keeps it
//! for as long as anything holds on to it: the socket or one of its streams.

use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use parties_plugin_api::Transport;
use socket2::SockRef;
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::time::{Sleep, sleep};

use super::errors::Fault;
use super::shortage::{Shortage, WHOLE_WRITE, attempt, is_short};
use super::traffic::{Direction, Gate, Traffic};
use super::{Family, Reach, bound_buffers, closing};
use crate::limits::{ACCEPT_AGAIN, CONNECTION_COST, MAX_BACKLOG, SENT_BEHIND, SOCKET_BUFFER};
use crate::open::Connection;

type Connecting = Pin<Box<dyn Future<Output = io::Result<TcpStream>> + Send>>;

enum State {
    /// It may have an address of its own already.
    New(TcpSocket),
    Connecting(Connecting),
    Connected(Arc<TcpStream>),
    Listening(Arc<TcpListener>),
    /// It could not connect.
    Over,
}

/// A socket of either version of WASI.
pub(super) struct Tcp {
    pub(super) family: Family,
    state: State,
    /// Why it could not connect, until somebody asks.
    failure: Option<io::Error>,
    is_bound: bool,
    /// It has one of the ports others may come to.
    is_open: bool,
    keeps_alive: bool,
    backlog: u32,
    has_reader: bool,
    has_writer: bool,
    reach: Arc<Reach>,
    place: Arc<Connection>,
}

/// What the system is asked to keep of what comes over a connection, and of
/// what goes, so that it keeps no more than [`SOCKET_BUFFER`] of either.
#[cfg(not(target_vendor = "apple"))]
pub(super) const STREAM_BUFFERS: [usize; 2] = [SOCKET_BUFFER; 2];

/// macOS keeps more than it is asked for (`tcp_mss` and `tcp_sbrcv_grow_rwin` of
/// its kernel). When a connection is made it rounds both up to whole segments.
/// Then it adds 16 segments to what comes, or 32 at the very most. To say it
/// anew when somebody was let in would only bring that about.
#[cfg(target_vendor = "apple")]
pub(super) const STREAM_BUFFERS: [usize; 2] =
    [SOCKET_BUFFER - 2 * 16 * SEGMENT, SOCKET_BUFFER - SEGMENT];

/// The largest segment on the way to the internet. Inside of a machine they are
/// eleven times as large, and there macOS keeps more than is said here.
#[cfg(target_vendor = "apple")]
const SEGMENT: usize = 1460;

/// A socket for a connection outward.
pub(super) fn new_socket(family: Family) -> io::Result<TcpSocket> {
    let socket = match family {
        Family::V4 => TcpSocket::new_v4()?,
        Family::V6 => TcpSocket::new_v6()?,
    };
    if family == Family::V6 {
        SockRef::from(&socket).set_only_v6(true)?;
    }
    bound_buffers(&SockRef::from(&socket), STREAM_BUFFERS)?;
    Ok(socket)
}

/// Connects to an address, if it may go there when its turn has come. An
/// attempt costs something, so that nobody makes them without end.
pub(super) async fn connect(
    socket: TcpSocket,
    address: SocketAddr,
    traffic: &Traffic,
    may: impl Fn(SocketAddr) -> bool,
) -> io::Result<TcpStream> {
    traffic.wait(Direction::Out, CONNECTION_COST).await;
    if !may(address) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    socket.connect(address).await
}

impl Tcp {
    pub(super) fn new(reach: &Arc<Reach>, family: Family) -> Result<Self, Fault> {
        let place = reach.place()?;
        let socket = new_socket(family)?;
        Ok(Self::with(reach, family, State::New(socket), place))
    }

    fn with(reach: &Arc<Reach>, family: Family, state: State, place: Arc<Connection>) -> Self {
        Self {
            family,
            state,
            failure: None,
            is_bound: false,
            is_open: false,
            keeps_alive: false,
            backlog: MAX_BACKLOG,
            has_reader: false,
            has_writer: false,
            reach: Arc::clone(reach),
            place,
        }
    }

    pub(super) fn bind(&mut self, address: SocketAddr) -> Result<(), Fault> {
        let State::New(socket) = &self.state else {
            return Err(Fault::InvalidState);
        };
        if self.is_bound {
            return Err(Fault::InvalidState);
        }
        let address = self.family.own(address)?;
        self.is_open = self.reach.check_own_address(address)?;
        // On Windows this lets others take the port away.
        #[cfg(not(windows))]
        socket.set_reuseaddr(true)?;
        socket.bind(address)?;
        self.is_bound = true;
        Ok(())
    }

    pub(super) fn is_bound(&self) -> bool {
        self.is_bound
    }

    pub(super) fn start_connect(&mut self, address: SocketAddr) -> Result<(), Fault> {
        if !matches!(self.state, State::New(_)) {
            return Err(Fault::InvalidState);
        }
        let address = self.family.other(address)?;
        self.reach.check_socket(Transport::Tcp, address)?;
        if let State::New(socket) = std::mem::replace(&mut self.state, State::Over) {
            let reach = Arc::clone(&self.reach);
            // The plugin may let it lie for longer than a name is known.
            let may = move |address| reach.check_socket(Transport::Tcp, address).is_ok();
            let traffic = Arc::clone(&self.reach.traffic);
            let connecting = async move { connect(socket, address, &traffic, may).await };
            self.state = State::Connecting(Box::pin(connecting));
        }
        Ok(())
    }

    /// Ready when it is connected, or could not be.
    pub(super) fn poll_connected(&mut self, context: &mut Context<'_>) -> Poll<()> {
        let State::Connecting(connecting) = &mut self.state else {
            return Poll::Ready(());
        };
        let stream = ready!(connecting.as_mut().poll(context));
        let stream = stream.and_then(|stream| {
            SockRef::from(&stream).set_keepalive(self.keeps_alive)?;
            Ok(Arc::new(stream))
        });
        self.state = match stream {
            Ok(stream) => State::Connected(stream),
            Err(error) => {
                self.failure = Some(error);
                State::Over
            }
        };
        Poll::Ready(())
    }

    /// The same with what came of it, which is told once.
    pub(super) fn poll_connect(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Fault>> {
        ready!(self.poll_connected(context));
        Poll::Ready(match (&self.state, self.failure.take()) {
            (State::Connected(_), _) => Ok(()),
            (_, Some(error)) => Err(error.into()),
            (_, None) => Err(Fault::InvalidState),
        })
    }

    pub(super) fn listen(&mut self) -> Result<Listening, Fault> {
        if !matches!(self.state, State::New(_)) {
            return Err(Fault::InvalidState);
        }
        // Without a port of its own it would get any.
        if !self.is_open {
            return Err(Fault::Denied);
        }
        let State::New(socket) = std::mem::replace(&mut self.state, State::Over) else {
            return Err(Fault::InvalidState);
        };
        let listener = Arc::new(socket.listen(self.backlog)?);
        self.state = State::Listening(Arc::clone(&listener));
        Ok(Listening {
            listener,
            family: self.family,
            keeps_alive: self.keeps_alive,
            reach: Arc::clone(&self.reach),
            again: None,
            came: None,
            _place: Arc::clone(&self.place),
        })
    }

    pub(super) fn is_listening(&self) -> bool {
        matches!(self.state, State::Listening(_))
    }

    /// The bytes that come. They are given out once.
    pub(super) fn receive(&mut self) -> Result<Receiving, Fault> {
        let State::Connected(stream) = &self.state else {
            return Err(Fault::InvalidState);
        };
        if std::mem::replace(&mut self.has_reader, true) {
            return Err(Fault::InvalidState);
        }
        Ok(Receiving::new(stream, &self.reach.traffic, &self.place))
    }

    /// Where the bytes go. It is given out once.
    pub(super) fn send(&mut self) -> Result<Sending, Fault> {
        let State::Connected(stream) = &self.state else {
            return Err(Fault::InvalidState);
        };
        if std::mem::replace(&mut self.has_writer, true) {
            return Err(Fault::InvalidState);
        }
        Ok(Sending::new(stream, &self.reach.traffic, &self.place))
    }

    pub(super) fn local_address(&self) -> Result<SocketAddr, Fault> {
        let address = match &self.state {
            State::New(socket) if self.is_bound => socket.local_addr(),
            State::Connected(stream) => stream.local_addr(),
            State::Listening(listener) => listener.local_addr(),
            _ => return Err(Fault::InvalidState),
        };
        Ok(address?)
    }

    pub(super) fn remote_address(&self) -> Result<SocketAddr, Fault> {
        match &self.state {
            State::Connected(stream) => Ok(stream.peer_addr()?),
            _ => Err(Fault::InvalidState),
        }
    }

    pub(super) fn set_backlog(&mut self, size: u64) -> Result<(), Fault> {
        if size == 0 {
            return Err(Fault::InvalidArgument);
        }
        if !matches!(self.state, State::New(_)) {
            return Err(Fault::NotSupported);
        }
        self.backlog = u32::try_from(size).map_or(MAX_BACKLOG, |size| size.min(MAX_BACKLOG));
        Ok(())
    }

    pub(super) fn keeps_alive(&self) -> bool {
        self.keeps_alive
    }

    pub(super) fn keep_alive(&mut self, keeps: bool) -> Result<(), Fault> {
        if let State::Connected(stream) = &self.state {
            SockRef::from(&**stream).set_keepalive(keeps)?;
        }
        self.keeps_alive = keeps;
        Ok(())
    }
}

/// Those who come in.
pub(super) struct Listening {
    listener: Arc<TcpListener>,
    family: Family,
    keeps_alive: bool,
    reach: Arc<Reach>,
    /// When it is tried again, after there was no place for another one.
    again: Option<Pin<Box<Sleep>>>,
    /// One that was waited for and not taken yet.
    came: Option<Tcp>,
    _place: Arc<Connection>,
}

impl Listening {
    /// Nobody is let in before there is a place for them.
    pub(super) fn poll_accept(&mut self, context: &mut Context<'_>) -> Poll<Tcp> {
        ready!(self.poll_ready(context));
        self.came.take().map_or(Poll::Pending, Poll::Ready)
    }

    pub(super) fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<()> {
        while self.came.is_none() {
            if let Some(again) = &mut self.again {
                ready!(again.as_mut().poll(context));
                self.again = None;
            }
            let came = match self.reach.place() {
                Ok(place) => ready!(self.listener.poll_accept(context))
                    .and_then(|(stream, _)| self.connected(stream, place)),
                Err(_) => Err(io::ErrorKind::WouldBlock.into()),
            };
            match came {
                Ok(socket) => self.came = Some(socket),
                // Whoever came may be gone again, and the system may be short
                // of something.
                Err(_) => self.again = Some(Box::pin(sleep(ACCEPT_AGAIN))),
            }
        }
        Poll::Ready(())
    }

    fn connected(&self, stream: TcpStream, place: Arc<Connection>) -> io::Result<Tcp> {
        SockRef::from(&stream).set_keepalive(self.keeps_alive)?;
        let state = State::Connected(Arc::new(stream));
        let mut socket = Tcp::with(&self.reach, self.family, state, place);
        socket.keeps_alive = self.keeps_alive;
        Ok(socket)
    }
}

/// The bytes that come over a connection.
pub(super) struct Receiving {
    stream: Arc<TcpStream>,
    gate: Gate,
    _place: Arc<Connection>,
}

impl Receiving {
    pub(super) fn new(
        stream: &Arc<TcpStream>,
        traffic: &Arc<Traffic>,
        place: &Arc<Connection>,
    ) -> Self {
        Self {
            stream: Arc::clone(stream),
            gate: Gate::new(Arc::clone(traffic), Direction::In),
            _place: Arc::clone(place),
        }
    }

    /// Whether it waits for its turn on the line, and not for the other side.
    pub(super) fn is_held_back(&self) -> bool {
        self.gate.is_closed()
    }

    /// Ready when [`poll_read`](Self::poll_read) has something to say.
    pub(super) fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<()> {
        // An error shows when it is read.
        let _ = ready!(self.stream.poll_read_ready(context));
        self.gate.poll_open(context)
    }

    /// Nothing at all is the end.
    pub(super) fn poll_read(
        &mut self,
        context: &mut Context<'_>,
        bytes: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        loop {
            ready!(self.stream.poll_read_ready(context))?;
            let taken = ready!(self.gate.poll_take(context, bytes.len()));
            let read = self.stream.try_read(&mut bytes[..taken]);
            self.gate
                .give_back(taken - read.as_ref().map_or(0, |read| *read));
            match read {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                read => return Poll::Ready(read),
            }
        }
    }
}

#[cfg(not(windows))]
impl Receiving {
    /// Throws away what comes until nothing more does.
    pub(super) async fn hear_out(&mut self) {
        let mut unread = [0; 4096];
        let mut read = 1;
        while read > 0 {
            let next = std::future::poll_fn(|context| self.poll_read(context, &mut unread));
            read = next.await.unwrap_or(0);
        }
    }
}

/// The bytes that go over a connection. Dropping it tells the other side that
/// there are no more.
pub(super) struct Sending {
    stream: Arc<TcpStream>,
    gate: Gate,
    shortage: Shortage,
    is_given_up: bool,
    /// How long the other side has when this was all of the connection.
    time: Duration,
    place: Arc<Connection>,
}

impl Sending {
    pub(super) fn new(
        stream: &Arc<TcpStream>,
        traffic: &Arc<Traffic>,
        place: &Arc<Connection>,
    ) -> Self {
        Self {
            stream: Arc::clone(stream),
            gate: Gate::new(Arc::clone(traffic), Direction::Out),
            shortage: Shortage::default(),
            is_given_up: false,
            time: SENT_BEHIND,
            place: Arc::clone(place),
        }
    }

    pub(super) fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<()> {
        ready!(self.shortage.poll_over(context));
        let _ = ready!(self.stream.poll_write_ready(context));
        self.gate.poll_open(context)
    }

    /// Whatever keeps it waiting, nothing of these bytes was taken then.
    pub(super) fn poll_write(
        &mut self,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        loop {
            ready!(self.shortage.poll_over(context));
            ready!(self.stream.poll_write_ready(context))?;
            let wanted = bytes.len().min(WHOLE_WRITE);
            let taken = ready!(self.gate.poll_take(context, wanted));
            let written = attempt(|| self.stream.try_write(&bytes[..taken]));
            self.gate
                .give_back(taken - written.as_ref().map_or(0, |written| *written));
            match written {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => self.shortage.end(),
                Err(error) if is_short(&error) => self.shortage.begin(),
                written => {
                    self.shortage.end();
                    return Poll::Ready(written);
                }
            }
        }
    }
}

impl Sending {
    /// Whether it waits for its turn on the line, and not for the other side.
    pub(super) fn is_held_back(&self) -> bool {
        self.gate.is_closed()
    }

    /// Whether the system had no memory for the last write.
    pub(super) fn is_short(&self) -> bool {
        self.shortage.is_there()
    }

    /// Drops it. When nobody else has a hold on the connection the other side
    /// has so long to take what the system still has.
    #[cfg(windows)]
    pub(super) fn close_in(mut self, time: Duration) {
        self.time = time;
    }

    #[cfg(not(windows))]
    pub(super) fn finish(&self) {
        closing::finish(&self.stream);
    }

    /// Ends the connection, and what the other side did not take yet with it.
    /// Else the system would keep both for minutes.
    pub(super) fn give_up(mut self) {
        // The connection may be gone already.
        let _ = self.stream.set_zero_linger();
        self.is_given_up = true;
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        // Windows forgets that it was given up when it has to say an end.
        if !self.is_given_up {
            closing::say_end(&self.stream, &self.place, self.time);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::future::poll_fn;

    use super::*;
    use crate::network::tests::{buffers, listener, reach};

    /// The most the system keeps each way of somebody who was let in. Inside of
    /// a machine macOS keeps more, as said at [`STREAM_BUFFERS`], but less than
    /// the 390 and 140 KiB of a connection nobody bounds.
    const MOST_OF_VISITORS: [usize; 2] = if cfg!(target_vendor = "apple") {
        [352 * 1024, 88 * 1024]
    } else {
        [SOCKET_BUFFER; 2]
    };

    #[tokio::test]
    async fn few_wait_to_be_let_in() {
        let (free, address) = listener();
        drop(free);
        let reach = reach(&[], Some(address.port()));
        let mut socket = Tcp::new(&reach, Family::V4).expect("a socket");
        socket.bind(address).expect("the port is open to it");
        socket.set_backlog(1000).expect("a number");
        let mut listening = socket.listen().expect("it may listen");
        let patience = Duration::from_millis(200);
        let mut came = Vec::new();
        while let Ok(stream) = std::net::TcpStream::connect_timeout(&address, patience) {
            came.push(stream);
            assert!(came.len() < 3 * MAX_BACKLOG as usize, "everybody waits");
        }
        // Linux lets in one more than it is asked for.
        assert!(came.len() >= MAX_BACKLOG as usize, "{}", came.len());
        // Those who came in take over how much the system keeps.
        let visitor = poll_fn(|context| listening.poll_accept(context)).await;
        let State::Connected(stream) = &visitor.state else {
            panic!("nobody came in");
        };
        let kept = buffers(&SockRef::from(stream));
        let is_bounded = kept
            .iter()
            .zip(MOST_OF_VISITORS)
            .all(|(kept, most)| *kept <= most);
        assert!(is_bounded, "{kept:?}");
    }
}
