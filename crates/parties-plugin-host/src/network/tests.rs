//! What a plugin cannot show from inside: that an address is looked at again
//! after a wait, what a socket gets from the system, and what goes on behind a
//! stream that was let go of. Nothing here leaves the machine.

use std::future::poll_fn;
use std::io::{self, Read};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::pin::pin;
use std::task::Waker;
use std::time::Duration;

use bytes::Bytes;
use socket2::SockRef;
use tokio::time::timeout;
use wasmtime_wasi::p2::{OutputStream, Pollable};

use super::errors::older;
use super::shortage::tests::{pattern, refuse};
use super::streams::Output;
use super::tcp::{STREAM_BUFFERS, Sending, Tcp, new_socket};
use super::traffic::Direction;
use super::udp::Udp;
use super::*;
use crate::limits::{NETWORK_STEP, SENT_BEHIND, SOCKET_BUFFER};
use crate::open::AllOpen;

/// A machine that is in no network but its own.
struct Alone;

impl Networks for Alone {
    fn read(&self) -> io::Result<Vec<Block>> {
        let loopback = Block::around(Ipv4Addr::LOCALHOST.into(), 8);
        Ok(loopback.into_iter().collect())
    }
}

/// A plugin that may go to `a.test`, which it looked up, and to these
/// addresses on loopback. Others may come to it at this port.
pub(super) fn reach(allowed: &[SocketAddr], listen_port: Option<u16>) -> Arc<Reach> {
    let all = AllNetwork {
        allowed: allowed.into(),
        listen_ports: listen_port.into_iter().collect(),
        traffic: Arc::new(AllTraffic::new(1000, 1000, Instant::now())),
        lookups: Arc::new(Semaphore::new(1)),
        tls: Tls::new(Vec::new()),
    };
    let rules = ["tcp://a.test:*", "udp://a.test:*"];
    let rules = rules.map(|rule| NetworkRule::parse(rule).expect("a rule"));
    let outside = Outside {
        networks: Arc::new(Alone),
        resolver: Arc::new(SystemResolver),
    };
    let places = Arc::new(AllOpen::new(100)).places(30).expect("places");
    let log = Arc::new(Log::default());
    let reach = Reach::new(rules.into(), all, outside, Arc::new(places), log);
    let home = vec![Ipv4Addr::LOCALHOST.into()];
    lock(&reach.known).remember("a.test".into(), home, Instant::now());
    Arc::new(reach)
}

/// As if five minutes had passed.
fn forget_names(reach: &Reach) {
    *lock(&reach.known) = Known::default();
}

/// Uses up what may be sent.
fn drain(reach: &Reach) {
    for step in [NETWORK_STEP, 100] {
        while reach
            .traffic
            .take(Direction::Out, step, Instant::now())
            .is_ok()
        {}
    }
}

fn is_denied<T>(result: Result<T, Fault>) -> bool {
    let denied = wasmtime_wasi::p2::bindings::sockets::network::ErrorCode::AccessDenied;
    result.is_err_and(|fault| older(&fault) == denied)
}

pub(super) fn listener() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("its address");
    (listener, address)
}

pub(super) async fn connected(reach: &Arc<Reach>, address: SocketAddr) -> Tcp {
    let mut socket = Tcp::new(reach, Family::V4).expect("a socket");
    socket.start_connect(address).expect("it may go there");
    let connected = poll_fn(|context| socket.poll_connect(context)).await;
    connected.expect("somebody listens");
    socket
}

/// A connection that has the last place. The system keeps less for the other
/// side than for this one. So whatever fills this side is more than the other
/// can have before it reads, also when the system only was slow to hand it on.
pub(super) async fn full() -> (Arc<Reach>, Tcp, TcpStream) {
    let (listener, address) = listener();
    let small = SockRef::from(&listener).set_recv_buffer_size(16 * 1024);
    small.expect("a buffer");
    let reach = reach(&[address], None);
    let socket = connected(&reach, address).await;
    let (peer, _) = listener.accept().expect("it came");
    // Nobody gives the others back.
    std::iter::from_fn(|| reach.place().ok()).for_each(std::mem::forget);
    (reach, socket, peer)
}

/// Sends until nothing more is taken, and answers how much that was.
pub(super) async fn fill(sending: &mut Sending) -> usize {
    let (mut sent, bytes) = (0, vec![0; 10_000]);
    let quiet = Duration::from_millis(200);
    let mut write = async || poll_fn(|context| sending.poll_write(context, &bytes)).await;
    while let Ok(taken) = timeout(quiet, write()).await {
        sent += taken.expect("it is open");
    }
    sent
}

#[tokio::test]
async fn an_address_is_looked_at_again_when_it_is_connected_to() {
    let (listener, address) = listener();
    listener.set_nonblocking(true).expect("it does not wait");
    let reach = reach(&[address], None);
    drop(connected(&reach, address).await);
    listener.accept().expect("that one came");
    let mut late = Tcp::new(&reach, Family::V4).expect("a socket");
    late.start_connect(address).expect("it may go there");
    forget_names(&reach);
    assert!(is_denied(
        poll_fn(|context| late.poll_connect(context)).await
    ));
    let nobody = listener.accept().expect_err("nobody came");
    assert_eq!(nobody.kind(), io::ErrorKind::WouldBlock);
}

#[tokio::test]
async fn an_address_is_looked_at_again_when_a_datagram_goes() {
    let peer = UdpSocket::bind("127.0.0.1:0").expect("a port");
    peer.set_nonblocking(true).expect("it does not wait");
    let address = peer.local_addr().expect("its address");
    let reach = reach(&[address], None);
    let socket = Udp::new(&reach, Family::V4).expect("a socket");
    let long = vec![0; 60_000];
    drain(&reach);
    {
        let mut late = pin!(socket.send(&long, Some(address)));
        let first = late
            .as_mut()
            .poll(&mut std::task::Context::from_waker(Waker::noop()));
        assert!(first.is_pending(), "it has to wait for its turn");
        forget_names(&reach);
        assert!(is_denied(late.await));
    }
    let nothing = peer.recv(&mut [0; 8]).expect_err("nothing came");
    assert_eq!(nothing.kind(), io::ErrorKind::WouldBlock);
}

#[tokio::test]
async fn an_attempt_to_connect_costs_something() {
    let reach = reach(&[], None);
    let nowhere = "192.0.2.1:80".parse().expect("an address");
    let start = Instant::now();
    for _ in 0..200 {
        let socket = new_socket(Family::V4).expect("a socket");
        let refused = tcp::connect(socket, nowhere, &reach.traffic, |_| false).await;
        refused.expect_err("it may not go there");
    }
    // 4 KiB each at a million bytes a second, a quarter of a second saved up.
    let least = Duration::from_millis(500);
    assert!(start.elapsed() > least, "{:?}", start.elapsed());
}

/// What the system says it keeps, each way.
pub(super) fn buffers(socket: &Socket) -> [usize; 2] {
    let coming = socket.recv_buffer_size().expect("it says");
    [coming, socket.send_buffer_size().expect("it says")]
}

#[tokio::test]
async fn the_system_keeps_no_more_of_a_socket_than_is_said() {
    let socket = new_socket(Family::V4).expect("a socket");
    assert_eq!(buffers(&SockRef::from(&socket)), STREAM_BUFFERS);
    let socket = super::udp::open(Family::V4, Family::V4.unspecified());
    let kept = buffers(&SockRef::from(&socket.expect("a socket")));
    assert_eq!(kept, [SOCKET_BUFFER; 2]);
}

/// Writes until nothing more is taken.
async fn fill_stream(output: &mut Output) {
    let quiet = Duration::from_millis(300);
    while timeout(quiet, output.ready()).await.is_ok() {
        let room = output.check_write().expect("it is open");
        output.write(Bytes::from(vec![0; room])).expect("it fits");
    }
}

#[tokio::test]
async fn what_is_sent_behind_a_stream_ends_after_a_while() {
    let (reach, mut socket, mut peer) = full().await;
    let sending = socket.send().expect("it is connected");
    drop(socket);
    let (mut output, end) = Output::new(sending);
    fill_stream(&mut output).await;
    assert!(matches!(output.check_write(), Ok(0)), "something waits");
    tokio::time::pause();
    drop(output);
    drop(end);
    tokio::time::sleep(SENT_BEHIND - Duration::from_secs(1)).await;
    assert!(reach.place().is_err());
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(reach.place().is_ok());
    // The system does not go on with it either.
    let mut heard = Vec::new();
    let end = peer.read_to_end(&mut heard);
    assert!(end.is_err(), "{} bytes and a good end", heard.len());
}

#[test]
fn what_a_run_did_not_send_when_it_ends_is_missed() {
    // The system takes all of it, or nothing.
    for (refusals, is_sent) in [(0, true), (usize::MAX, false)] {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let said = pattern(2000);
        let (_reach, mut peer) = runtime.block_on(async {
            let (reach, mut socket, peer) = full().await;
            let (mut output, end) = Output::new(socket.send().expect("it is connected"));
            drop(socket);
            refuse(refusals);
            output.write(Bytes::from(said.clone())).expect("it fits");
            drop((output, end));
            (reach, peer)
        });
        drop(runtime);
        refuse(0);
        let mut heard = Vec::new();
        let is_good = peer.read_to_end(&mut heard).is_ok();
        assert_eq!((is_good, heard == said), (is_sent, is_sent));
    }
}
