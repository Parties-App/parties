//! UDP. The system is never told whom a socket is connected to: every
//! datagram is looked at here, those that go and those that come.

use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use parties_plugin_api::Transport;
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tokio::time::{self, sleep, sleep_until};

use super::errors::Fault;
use super::shortage::{attempt, is_short};
use super::traffic::Direction;
use super::{Family, Reach, bound_buffers};
use crate::held::Holding;
use crate::limits::{
    DATAGRAM_COST, MAX_DATAGRAM_LEN, MAX_WAITING_DATAGRAMS_LEN, SHORTAGE_PAUSE, SOCKET_BUFFER,
};
use crate::meter::lock;
use crate::open::Connection;

/// A socket of either version of WASI.
pub(super) struct Udp {
    pub(super) family: Family,
    bound: OnceLock<Bound>,
    peer: Mutex<Option<SocketAddr>>,
    /// The datagrams that wait for their turn.
    waiting: Holding,
    /// Until when there is no use in sending, for the system was short of
    /// memory.
    short_until: Mutex<Option<time::Instant>>,
    reach: Arc<Reach>,
    _place: Arc<Connection>,
}

/// It is with the system from the moment it has an address of its own.
struct Bound {
    socket: UdpSocket,
    /// It has one of the ports others may come to.
    is_open: bool,
}

/// What a socket of the system had to say.
enum Came {
    Datagram(Vec<u8>, SocketAddr),
    /// Something came that is not for the plugin.
    Other,
    /// Whoever asks has to wait.
    Nothing,
}

impl Udp {
    pub(super) fn new(reach: &Arc<Reach>, family: Family) -> Result<Self, Fault> {
        Ok(Self {
            family,
            bound: OnceLock::new(),
            peer: Mutex::default(),
            waiting: Holding::new(MAX_WAITING_DATAGRAMS_LEN),
            short_until: Mutex::default(),
            reach: Arc::clone(reach),
            _place: reach.place()?,
        })
    }

    pub(super) fn bind(&self, address: SocketAddr) -> Result<(), Fault> {
        if self.bound.get().is_some() {
            return Err(Fault::InvalidState);
        }
        let address = self.family.own(address)?;
        let is_open = self.reach.check_own_address(address)?;
        let socket = open(self.family, address)?;
        let bound = Bound { socket, is_open };
        self.bound.set(bound).map_err(|_| Fault::InvalidState)
    }

    pub(super) fn is_bound(&self) -> bool {
        self.bound.get().is_some()
    }

    fn bound(&self) -> Result<&Bound, Fault> {
        self.bound.get().ok_or(Fault::InvalidState)
    }

    /// The socket, with an address the system chose if it has none.
    fn bound_somewhere(&self) -> Result<&Bound, Fault> {
        if !self.is_bound() {
            self.bind(self.family.unspecified())?;
        }
        self.bound()
    }

    /// From now on it is with this one only, or with nobody.
    pub(super) fn connect(&self, peer: Option<SocketAddr>) -> Result<(), Fault> {
        let peer = match peer {
            None => None,
            Some(peer) => {
                let peer = self.family.other(peer)?;
                self.reach.check_socket(Transport::Udp, peer)?;
                self.bound_somewhere()?;
                Some(peer)
            }
        };
        *lock(&self.peer) = peer;
        Ok(())
    }

    /// Where a datagram goes, if it may go there now.
    fn target(&self, len: usize, to: Option<SocketAddr>) -> Result<SocketAddr, Fault> {
        if len > MAX_DATAGRAM_LEN {
            return Err(Fault::DatagramTooLarge);
        }
        let to = to.map(|to| self.family.other(to)).transpose()?;
        let target = match (*lock(&self.peer), to) {
            (Some(peer), None) => peer,
            (Some(peer), Some(to)) if peer == to => peer,
            (None, Some(to)) => to,
            _ => return Err(Fault::InvalidArgument),
        };
        self.reach.check_socket(Transport::Udp, target)?;
        Ok(target)
    }

    pub(super) async fn send(&self, data: &[u8], to: Option<SocketAddr>) -> Result<(), Fault> {
        self.target(data.len(), to)?;
        let bound = self.bound_somewhere()?;
        let cost = data.len() + DATAGRAM_COST;
        let _waiting = self.waiting.hold(cost).ok_or(Fault::NoMemory)?;
        self.reach.traffic.wait(Direction::Out, cost).await;
        loop {
            bound.socket.writable().await?;
            // Time passed, and the peer may be another one.
            let target = self.target(data.len(), to)?;
            match attempt(|| bound.socket.try_send_to(data, target)) {
                Ok(_) => return Ok(()),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                Err(error) if is_short(&error) => sleep(SHORTAGE_PAUSE).await,
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// Sends it if that needs no waiting, and says whether it did.
    pub(super) fn try_send(&self, data: &[u8], to: Option<SocketAddr>) -> Result<bool, Fault> {
        let target = self.target(data.len(), to)?;
        let bound = self.bound()?;
        let traffic = &self.reach.traffic;
        let taken = traffic.take(Direction::Out, data.len() + DATAGRAM_COST, Instant::now());
        let Ok(taken) = taken else {
            return Ok(false);
        };
        let error = match attempt(|| bound.socket.try_send_to(data, target)) {
            Ok(_) => return Ok(true),
            Err(error) => error,
        };
        if is_short(&error) {
            *lock(&self.short_until) = Some(time::Instant::now() + SHORTAGE_PAUSE);
        } else if error.kind() != io::ErrorKind::WouldBlock {
            return Err(error.into());
        }
        traffic.give_back(Direction::Out, taken);
        Ok(false)
    }

    pub(super) async fn receive(&self) -> Result<(Vec<u8>, SocketAddr), Fault> {
        let bound = self.bound()?;
        loop {
            bound.socket.readable().await?;
            self.reach.traffic.open(Direction::In).await;
            match self.next(bound)? {
                Came::Datagram(data, from) => return Ok((data, from)),
                // Others on this thread have their turn before the next one.
                Came::Other => tokio::task::yield_now().await,
                Came::Nothing => {}
            }
        }
    }

    /// Up to so many of the datagrams that are there.
    pub(super) fn try_receive(&self, most: usize) -> Result<Vec<(Vec<u8>, SocketAddr)>, Fault> {
        let bound = self.bound()?;
        let mut datagrams = Vec::new();
        for _ in 0..most {
            match self.next(bound) {
                Ok(Came::Datagram(data, from)) => datagrams.push((data, from)),
                Ok(Came::Other) => {}
                Ok(Came::Nothing) => break,
                // It comes again behind those that did arrive.
                Err(_) if !datagrams.is_empty() => break,
                Err(error) => return Err(error.into()),
            }
        }
        Ok(datagrams)
    }

    fn next(&self, bound: &Bound) -> io::Result<Came> {
        let traffic = &self.reach.traffic;
        let largest = MAX_DATAGRAM_LEN + DATAGRAM_COST;
        let Ok(taken) = traffic.take(Direction::In, largest, Instant::now()) else {
            return Ok(Came::Nothing);
        };
        let mut data = vec![0; MAX_DATAGRAM_LEN];
        let came = bound.socket.try_recv_from(&mut data);
        let cost = came.as_ref().map_or(0, |(len, _)| len + DATAGRAM_COST);
        traffic.give_back(Direction::In, taken.saturating_sub(cost));
        match came {
            Ok((len, from)) => {
                let from = SocketAddr::new(from.ip(), from.port());
                if !self.may_come_from(bound, from) {
                    return Ok(Came::Other);
                }
                data.truncate(len);
                data.shrink_to_fit();
                Ok(Came::Datagram(data, from))
            }
            Err(error) => match error.kind() {
                io::ErrorKind::WouldBlock => Ok(Came::Nothing),
                // Windows tells here that something sent before did not
                // arrive, which says nothing about what comes.
                io::ErrorKind::ConnectionReset => Ok(Came::Other),
                _ => Err(error),
            },
        }
    }

    fn may_come_from(&self, bound: &Bound, from: SocketAddr) -> bool {
        match *lock(&self.peer) {
            Some(peer) => peer == from,
            None => bound.is_open || self.reach.check_socket(Transport::Udp, from).is_ok(),
        }
    }

    /// Waits until something can be received.
    pub(super) async fn ready_to_receive(&self) {
        match self.bound() {
            // An error shows when it is received.
            Ok(bound) => drop(bound.socket.readable().await),
            Err(_) => return,
        }
        self.reach.traffic.open(Direction::In).await;
    }

    /// Waits until something can be sent.
    pub(super) async fn ready_to_send(&self) {
        match self.bound() {
            Ok(bound) => drop(bound.socket.writable().await),
            Err(_) => return,
        }
        let short_until = *lock(&self.short_until);
        if let Some(until) = short_until {
            sleep_until(until).await;
        }
        self.reach.traffic.open(Direction::Out).await;
    }

    pub(super) fn local_address(&self) -> Result<SocketAddr, Fault> {
        Ok(self.bound()?.socket.local_addr()?)
    }

    pub(super) fn remote_address(&self) -> Result<SocketAddr, Fault> {
        lock(&self.peer).ok_or(Fault::InvalidState)
    }
}

pub(super) fn open(family: Family, address: SocketAddr) -> io::Result<UdpSocket> {
    let domain = Domain::for_address(address);
    let socket = Socket::new(domain, Type::DGRAM, Some(Protocol::UDP))?;
    if family == Family::V6 {
        socket.set_only_v6(true)?;
    }
    bound_buffers(&socket, [SOCKET_BUFFER; 2])?;
    socket.set_nonblocking(true)?;
    socket.bind(&address.into())?;
    UdpSocket::from_std(socket.into())
}
