//! What a plugin may reach (docs/architecture/21-plugins.md, section 4.2).
//!
//! Whatever connects or sends asks [`Reach`] for the very address it goes to,
//! right before it goes there: `network` in the manifest must let it, and the
//! address must be on the internet. wasmtime-wasi has sockets of its own.
//! They are not used, because their streams outlive the socket and tell nobody
//! what goes through them, so that neither the connections nor the bytes could
//! be counted.

mod addresses;
mod closing;
mod errors;
mod http;
mod names;
mod own;
mod shortage;
mod streams;
mod tcp;
mod traffic;
mod udp;
mod wasi2;
mod wasi3;

#[cfg(test)]
mod tests;

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use parties_plugin_api::{Host, NetworkRule, Transport};
use socket2::Socket;
use tokio::sync::Semaphore;
use wasmtime::component::{HasData, ResourceTable};

pub use addresses::Block;
use errors::Fault;
pub(crate) use http::{Tls, WebHooks};
use names::{Known, Lookups};
pub use names::{Resolver, SystemResolver};
use own::Own;
pub use own::{Networks, SystemNetworks};
pub(crate) use traffic::{AllTraffic, Traffic};

use crate::log::Log;
use crate::meter::lock;
use crate::open::{Connection, Places};

pub(crate) use http::add_to_linker as add_http_to_linker;
pub(crate) use wasi2::add_to_linker as add_wasi2_to_linker;
pub(crate) use wasi3::add_to_linker as add_wasi3_to_linker;

/// Where a run learns about the world outside. Tests have a world of their
/// own.
#[derive(Clone)]
pub struct Outside {
    /// The networks of the machine.
    pub networks: Arc<dyn Networks>,
    /// Who knows the addresses of names.
    pub resolver: Arc<dyn Resolver>,
}

impl Default for Outside {
    fn default() -> Self {
        Self {
            networks: Arc::new(SystemNetworks),
            resolver: Arc::new(SystemResolver),
        }
    }
}

/// What all plugins of a host have together of the network.
#[derive(Clone)]
pub(crate) struct AllNetwork {
    /// Addresses the host of the server lets plugins reach though they are not
    /// on the internet.
    pub(crate) allowed: Arc<[SocketAddr]>,
    /// The ports a plugin may listen on.
    pub(crate) listen_ports: Arc<[u16]>,
    pub(crate) traffic: Arc<AllTraffic>,
    pub(crate) lookups: Arc<Semaphore>,
    pub(crate) tls: Tls,
}

/// What one run may reach, shared by everything it has open.
pub(crate) struct Reach {
    rules: Vec<NetworkRule>,
    all: AllNetwork,
    own: Mutex<Own>,
    known: Mutex<Known>,
    lookups: Lookups,
    places: Arc<Places>,
    traffic: Arc<Traffic>,
    log: Arc<Log>,
}

impl Reach {
    pub(crate) fn new(
        rules: Vec<NetworkRule>,
        all: AllNetwork,
        outside: Outside,
        places: Arc<Places>,
        log: Arc<Log>,
    ) -> Self {
        let traffic = Traffic::new(Arc::clone(&all.traffic), Instant::now());
        Self {
            rules,
            own: Mutex::new(Own::new(outside.networks, Arc::clone(&log))),
            known: Mutex::default(),
            lookups: Lookups::new(outside.resolver, Arc::clone(&all.lookups)),
            places,
            traffic: Arc::new(traffic),
            log,
            all,
        }
    }

    /// A place for a connection, before it is made.
    fn place(&self) -> Result<Arc<Connection>, Fault> {
        let place = self.places.connection().ok_or(Fault::NoPlace)?;
        Ok(Arc::new(place))
    }

    /// Whether this address is one for plugins at all, whatever `network`
    /// says.
    fn is_reachable(&self, address: SocketAddr) -> bool {
        let Some(own) = lock(&self.own).networks(Instant::now()) else {
            return false;
        };
        addresses::is_outside(address.ip(), &own)
            || addresses::is_allowed(address, &self.all.allowed)
    }

    /// Whether some port of it may be.
    fn is_reachable_somewhere(&self, address: IpAddr) -> bool {
        let mut allowed = self.all.allowed.iter();
        self.is_reachable(SocketAddr::new(address, 0))
            || allowed.any(|one| self.is_reachable(SocketAddr::new(address, one.port())))
    }

    /// Whether a socket may go to this address now.
    fn check_socket(&self, transport: Transport, address: SocketAddr) -> Result<(), Fault> {
        let allows = |host: &Host| {
            let mut rules = self.rules.iter();
            rules.any(|rule| rule.allows_socket(transport, host, address.port()))
        };
        let is_named = allows(&Host::Address(address.ip())) || {
            let mut known = lock(&self.known);
            let mut names = known.names(address.ip(), Instant::now());
            names.any(|name| allows(&Host::Name(name.to_owned())))
        };
        if is_named && self.is_reachable(address) {
            Ok(())
        } else {
            Err(Fault::Denied)
        }
    }

    /// Whether a socket may have this address of its own, and whether others
    /// may come to it there.
    fn check_own_address(&self, address: SocketAddr) -> Result<bool, Fault> {
        if self.all.listen_ports.contains(&address.port()) {
            return Ok(true);
        }
        // Whoever only goes outward leaves both to the system.
        if address.port() == 0 && address.ip().is_unspecified() {
            return Ok(false);
        }
        Err(Fault::Denied)
    }

    /// The addresses of a name a plugin asks for, those that it may reach.
    async fn look_up(&self, name: &str) -> Result<Vec<IpAddr>, Fault> {
        let host = Host::parse(name).map_err(|_| Fault::InvalidArgument)?;
        match host {
            // Nobody has to be asked, and it says nothing new.
            Host::Address(address) => Ok(vec![address]),
            Host::Name(_) if !self.rules.iter().any(|rule| rule.allows_lookup(&host)) => {
                Err(Fault::Denied)
            }
            Host::Name(name) => self.resolve(name, self.place()?).await,
        }
    }

    /// The addresses of a name that `network` allows.
    async fn resolve(&self, name: String, place: Arc<Connection>) -> Result<Vec<IpAddr>, Fault> {
        let found = self.lookups.resolve(name.clone(), place).await;
        let mut addresses = Vec::new();
        for address in found.map_err(|_| Fault::Unresolvable)? {
            let address = address.to_canonical();
            if !addresses.contains(&address) {
                addresses.push(address);
            }
        }
        if addresses.is_empty() {
            return Err(Fault::Unresolvable);
        }
        addresses.retain(|address| self.is_reachable_somewhere(*address));
        if addresses.is_empty() {
            let line = format!("{name} leads to no address a plugin may reach");
            self.log.note(&line);
            return Err(Fault::Denied);
        }
        lock(&self.known).remember(name, addresses.clone(), Instant::now());
        Ok(addresses)
    }
}

/// Bounds what the system keeps of a socket, which is memory that no plugin is
/// asked for: so much of what comes, and of what goes.
fn bound_buffers(socket: &Socket, [coming, going]: [usize; 2]) -> io::Result<()> {
    socket.set_recv_buffer_size(coming)?;
    socket.set_send_buffer_size(going)?;
    // Linux gives twice what it is asked for.
    if socket.recv_buffer_size()? > coming {
        socket.set_recv_buffer_size(coming / 2)?;
    }
    if socket.send_buffer_size()? > going {
        socket.set_send_buffer_size(going / 2)?;
    }
    Ok(())
}

/// IPv4 or IPv6. A socket has one of them, and an IPv4 address inside an IPv6
/// one is no address for either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    V4,
    V6,
}

impl Family {
    fn unspecified(self) -> SocketAddr {
        match self {
            Self::V4 => SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), 0),
            Self::V6 => SocketAddr::new(Ipv6Addr::UNSPECIFIED.into(), 0),
        }
    }

    /// An address the system is given: only what was looked at is in it, and
    /// neither a zone nor a label.
    fn own(self, address: SocketAddr) -> Result<SocketAddr, Fault> {
        let ip = address.ip();
        let is_mine = match self {
            Self::V4 => ip.is_ipv4(),
            Self::V6 => ip.is_ipv6() && ip.to_canonical().is_ipv6(),
        };
        if is_mine {
            Ok(SocketAddr::new(ip, address.port()))
        } else {
            Err(Fault::InvalidArgument)
        }
    }

    /// The same for an address of somebody else.
    fn other(self, address: SocketAddr) -> Result<SocketAddr, Fault> {
        if address.port() == 0 || address.ip().is_unspecified() {
            return Err(Fault::InvalidArgument);
        }
        self.own(address)
    }
}

/// The type wasmtime finds the implementation of `wasi:sockets` by.
pub(crate) struct Network;

impl HasData for Network {
    type Data<'a> = NetworkView<'a>;
}

/// The network, as a call of the plugin sees it.
pub(crate) struct NetworkView<'a> {
    pub(crate) table: &'a mut ResourceTable,
    pub(crate) reach: &'a Arc<Reach>,
}
