//! The networks the machine itself is in. They change while a server runs, so
//! they are read again when the last answer is a minute old.

use std::io;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;

use if_addrs::{IfAddr, Interface};

use super::addresses::Block;
use crate::limits::{MAX_OWN_NETWORKS, OWN_NETWORKS_KNOWN};
use crate::log::Log;

/// The addresses of the machine and what it is directly connected to.
pub trait Networks: Send + Sync + 'static {
    /// Every address of the machine with the length of its network. It is
    /// called on the thread of a plugin.
    ///
    /// # Errors
    ///
    /// When the system does not say. Plugins have no network then.
    fn read(&self) -> io::Result<Vec<Block>>;
}

/// The networks as the system lists them.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemNetworks;

impl Networks for SystemNetworks {
    fn read(&self) -> io::Result<Vec<Block>> {
        if_addrs::get_if_addrs()?.iter().map(network).collect()
    }
}

/// The network of one address of the machine.
///
/// A length may be missing. In the machine itself there are no neighbours, and
/// at a tunnel seldom more than its other end, so that the address stands for
/// all of it. Elsewhere there may be some that nobody would know of: macOS leaves
/// the kind of a mask out when a program gave the address without one or the
/// mask by itself (`in_control` of its kernel), and `if_addrs` reads no mask
/// then, though the network has one.
fn network(interface: &Interface) -> io::Result<Block> {
    let (address, prefix, bits) = match &interface.addr {
        IfAddr::V4(own) => (IpAddr::from(own.ip), own.prefixlen, 32),
        IfAddr::V6(own) => (IpAddr::from(own.ip), own.prefixlen, 128),
    };
    let has_neighbours = !interface.is_p2p && !address.is_loopback();
    let network = match Block::around(address, prefix) {
        None if !has_neighbours => Block::around(address, bits),
        network => network,
    };
    network.ok_or_else(|| {
        let name = &interface.name;
        io::Error::other(format!("the system gives no usable netmask for {name}"))
    })
}

/// What a run knows of them.
pub(super) struct Own {
    source: Arc<dyn Networks>,
    log: Arc<Log>,
    /// None when they could not be read.
    known: Option<(Instant, Option<Arc<[Block]>>)>,
}

impl Own {
    pub(super) fn new(source: Arc<dyn Networks>, log: Arc<Log>) -> Self {
        Self {
            source,
            log,
            known: None,
        }
    }

    /// The networks, or nothing when nobody knows them.
    pub(super) fn networks(&mut self, now: Instant) -> Option<Arc<[Block]>> {
        if let Some((read, networks)) = &self.known
            && now.saturating_duration_since(*read) < OWN_NETWORKS_KNOWN
        {
            return networks.clone();
        }
        let networks = match self.source.read() {
            Ok(networks) if networks.len() <= MAX_OWN_NETWORKS => Some(networks.into()),
            Ok(_) => self.unknown("there are too many of them"),
            Err(error) => self.unknown(&error.to_string()),
        };
        self.known = Some((now, networks.clone()));
        networks
    }

    fn unknown(&self, reason: &str) -> Option<Arc<[Block]>> {
        let line = format!(
            "the plugin has no network: the networks of this machine cannot be read, {reason}"
        );
        self.log.note(&line);
        None
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};
    use std::sync::Mutex;
    use std::time::Duration;

    use if_addrs::{IfOperStatus, Ifv4Addr, Ifv6Addr};

    use super::*;

    /// Gives these answers one after another.
    struct Answers(Mutex<Vec<io::Result<Vec<Block>>>>);

    impl Networks for Answers {
        fn read(&self) -> io::Result<Vec<Block>> {
            self.0.lock().expect("the answers").remove(0)
        }
    }

    fn block(last: u8) -> Block {
        Block::around(IpAddr::from([84, 0, 0, last]), 24).expect("a network")
    }

    #[test]
    fn they_are_read_again_after_a_minute_and_not_before() {
        let answers = vec![
            Ok(vec![block(1)]),
            Err(io::ErrorKind::PermissionDenied.into()),
            Ok(vec![block(2); MAX_OWN_NETWORKS + 1]),
            Ok(vec![block(3)]),
        ];
        let log = Arc::new(Log::default());
        let mut own = Own::new(Arc::new(Answers(Mutex::new(answers))), Arc::clone(&log));
        let start = Instant::now();
        let mut at = |seconds| {
            let networks = own.networks(start + Duration::from_secs(seconds));
            networks.map(|networks| networks.to_vec())
        };
        assert_eq!(at(0), Some(vec![block(1)]));
        assert_eq!(at(59), Some(vec![block(1)]));
        // Not known is not the same as none.
        assert_eq!(at(60), None);
        assert_eq!(at(119), None);
        assert_eq!(at(120), None);
        assert_eq!(at(180), Some(vec![block(3)]));
        assert_eq!(log.lines().len(), 2);
    }

    /// An address as the system lists it.
    fn listed(address: &str, prefixlen: u8, is_p2p: bool) -> Interface {
        let addr = match address.parse().expect("an address") {
            IpAddr::V4(ip) => IfAddr::V4(Ifv4Addr {
                ip,
                netmask: Ipv4Addr::UNSPECIFIED,
                prefixlen,
                broadcast: None,
            }),
            IpAddr::V6(ip) => IfAddr::V6(Ifv6Addr {
                ip,
                netmask: Ipv6Addr::UNSPECIFIED,
                prefixlen,
                broadcast: None,
            }),
        };
        Interface {
            name: "net7".into(),
            addr,
            index: None,
            oper_status: IfOperStatus::Up,
            is_p2p,
            mac_addr: None,
            #[cfg(windows)]
            adapter_name: String::new(),
        }
    }

    #[test]
    fn an_address_without_a_netmask_is_closed_itself_or_nothing_is_known() {
        let (tunnel, other) = (true, false);
        for (address, given, is_p2p, expected) in [
            ("84.0.0.1", 24, other, Some(24)),
            ("84.0.0.1", 24, tunnel, Some(24)),
            ("84.0.0.1", 0, tunnel, Some(32)),
            ("2a00::1", 0, tunnel, Some(128)),
            // What Windows says when it knows none.
            ("84.0.0.1", 255, tunnel, Some(32)),
            ("127.0.0.2", 0, other, Some(32)),
            // There may be neighbours.
            ("84.0.0.1", 0, other, None),
            ("2a00::1", 0, other, None),
            ("84.0.0.1", 255, other, None),
        ] {
            let network = network(&listed(address, given, is_p2p));
            let own = address.parse().expect("an address");
            let expected = expected.and_then(|prefix| Block::around(own, prefix));
            assert_eq!(
                network.as_ref().ok(),
                expected.as_ref(),
                "{address}/{given}"
            );
            if let Err(error) = network {
                let error = error.to_string();
                assert!(error.contains("netmask for net7"), "{error}");
                assert!(!error.contains(address), "{error}");
            }
        }
    }

    #[test]
    fn this_machine_has_some() {
        let networks = SystemNetworks.read().expect("the system says");
        let loopback = IpAddr::from([127, 0, 0, 1]);
        assert!(networks.contains(&Block::around(loopback, 8).expect("a network")));
    }
}
