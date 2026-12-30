//! Which addresses are on the internet, and which belong to the machine or its
//! owner (docs/architecture/21-plugins.md, section 4.2). Everything here is a
//! function of what it is given; who reads the networks of the machine is
//! [`own`](super::own).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// A block of addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    address: IpAddr,
    prefix: u8,
}

impl Block {
    /// The block of this prefix length around an address. None when the
    /// address has fewer bits, or the prefix is empty: that is every address
    /// there is, which no network is.
    #[must_use]
    pub fn around(address: IpAddr, prefix: u8) -> Option<Self> {
        let bits = if address.is_ipv4() { 32 } else { 128 };
        (1..=bits)
            .contains(&prefix)
            .then_some(Self { address, prefix })
    }

    fn has(&self, address: IpAddr) -> bool {
        match (self.address, address) {
            (IpAddr::V4(block), IpAddr::V4(address)) => {
                let differs = u32::from(block) ^ u32::from(address);
                differs.leading_zeros() >= u32::from(self.prefix)
            }
            (IpAddr::V6(block), IpAddr::V6(address)) => {
                let differs = u128::from(block) ^ u128::from(address);
                differs.leading_zeros() >= u32::from(self.prefix)
            }
            _ => false,
        }
    }
}

/// A line of a registry: what it is called there, the block, and whether it is
/// globally reachable.
type Entry = (&'static str, Block, bool);

const fn v4(address: [u8; 4], prefix: u8) -> Block {
    let [a, b, c, d] = address;
    Block {
        address: IpAddr::V4(Ipv4Addr::new(a, b, c, d)),
        prefix,
    }
}

/// With the first four groups of the address.
const fn v6(start: [u16; 4], prefix: u8) -> Block {
    let [a, b, c, d] = start;
    Block {
        address: IpAddr::V6(Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0)),
        prefix,
    }
}

/// One address of the block IANA gives to protocols.
const fn protocol(last: u16) -> Block {
    Block {
        address: IpAddr::V6(Ipv6Addr::new(0x2001, 1, 0, 0, 0, 0, 0, last)),
        prefix: 128,
    }
}

/// The IANA IPv4 Special-Purpose Address Registry, and the multicast
/// addresses, which have a registry of their own. What is in none of these is
/// globally reachable.
const SPECIAL_V4: &[Entry] = &[
    ("This network", v4([0, 0, 0, 0], 8), false),
    ("Private-Use", v4([10, 0, 0, 0], 8), false),
    ("Shared Address Space", v4([100, 64, 0, 0], 10), false),
    ("Loopback", v4([127, 0, 0, 0], 8), false),
    ("Link Local", v4([169, 254, 0, 0], 16), false),
    ("Private-Use", v4([172, 16, 0, 0], 12), false),
    ("IETF Protocol Assignments", v4([192, 0, 0, 0], 24), false),
    (
        "Port Control Protocol Anycast",
        v4([192, 0, 0, 9], 32),
        true,
    ),
    (
        "Traversal Using Relays around NAT Anycast",
        v4([192, 0, 0, 10], 32),
        true,
    ),
    ("Documentation (TEST-NET-1)", v4([192, 0, 2, 0], 24), false),
    ("AS112-v4", v4([192, 31, 196, 0], 24), true),
    ("AMT", v4([192, 52, 193, 0], 24), true),
    (
        "Deprecated (6to4 Relay Anycast)",
        v4([192, 88, 99, 0], 24),
        false,
    ),
    ("Private-Use", v4([192, 168, 0, 0], 16), false),
    (
        "Direct Delegation AS112 Service",
        v4([192, 175, 48, 0], 24),
        true,
    ),
    ("Benchmarking", v4([198, 18, 0, 0], 15), false),
    (
        "Documentation (TEST-NET-2)",
        v4([198, 51, 100, 0], 24),
        false,
    ),
    (
        "Documentation (TEST-NET-3)",
        v4([203, 0, 113, 0], 24),
        false,
    ),
    ("Multicast", v4([224, 0, 0, 0], 4), false),
    ("Reserved", v4([240, 0, 0, 0], 4), false),
];

/// The IANA IPv6 Special-Purpose Address Registry. Of what is in none of these
/// only [`GLOBAL_UNICAST`] is given out: loopback, unspecified, unique-local,
/// link-local and multicast addresses are outside of it.
///
/// For Teredo and 6to4 the registry has no answer (N/A). Such an address is as
/// good as the IPv4 addresses in it, which are looked at as well.
const SPECIAL_V6: &[Entry] = &[
    ("IPv4-IPv6 Translat.", NAT64, true),
    (
        "IETF Protocol Assignments",
        v6([0x2001, 0, 0, 0], 23),
        false,
    ),
    ("TEREDO", TEREDO, true),
    ("Port Control Protocol Anycast", protocol(1), true),
    (
        "Traversal Using Relays around NAT Anycast",
        protocol(2),
        true,
    ),
    (
        "DNS-SD Service Registration Protocol Anycast",
        protocol(3),
        true,
    ),
    ("Benchmarking", v6([0x2001, 2, 0, 0], 48), false),
    ("AMT", v6([0x2001, 3, 0, 0], 32), true),
    ("AS112-v6", v6([0x2001, 4, 0x112, 0], 48), true),
    (
        "Deprecated (previously ORCHID)",
        v6([0x2001, 0x10, 0, 0], 28),
        false,
    ),
    ("ORCHIDv2", v6([0x2001, 0x20, 0, 0], 28), true),
    (
        "Drone Remote ID Protocol Entity Tags",
        v6([0x2001, 0x30, 0, 0], 28),
        true,
    ),
    ("Documentation", v6([0x2001, 0xdb8, 0, 0], 32), false),
    ("6to4", SIX_TO_FOUR, true),
    (
        "Direct Delegation AS112 Service",
        v6([0x2620, 0x4f, 0x8000, 0], 48),
        true,
    ),
    ("Documentation", v6([0x3fff, 0, 0, 0], 20), false),
];

const GLOBAL_UNICAST: Block = v6([0x2000, 0, 0, 0], 3);
const NAT64: Block = v6([0x64, 0xff9b, 0, 0], 96);
const TEREDO: Block = v6([0x2001, 0, 0, 0], 32);
const SIX_TO_FOUR: Block = v6([0x2002, 0, 0, 0], 16);

/// Whether the registries call this address, taken as it is, reachable.
fn is_global(address: IpAddr) -> bool {
    let (table, otherwise) = match address {
        IpAddr::V4(_) => (SPECIAL_V4, true),
        IpAddr::V6(_) => (SPECIAL_V6, GLOBAL_UNICAST.has(address)),
    };
    let nearest = table
        .iter()
        .filter(|(_, block, _)| block.has(address))
        .max_by_key(|(_, block, _)| block.prefix);
    nearest.map_or(otherwise, |(_, _, reachable)| *reachable)
}

/// The IPv4 addresses inside an IPv6 one: where a machine on the way, or this
/// one, sends the packet on to.
fn inner(address: IpAddr) -> Vec<Ipv4Addr> {
    let IpAddr::V6(outer) = address else {
        return Vec::new();
    };
    let bits = u128::from(outer);
    // The 32 bits that start at this one.
    let at = |start: u32| Ipv4Addr::from((bits >> (96 - start)) as u32);
    if NAT64.has(address) {
        vec![at(96)]
    } else if SIX_TO_FOUR.has(address) {
        vec![at(16)]
    } else if TEREDO.has(address) {
        // The server, and the client with every bit turned around.
        vec![at(32), Ipv4Addr::from(!u32::from(at(96)))]
    } else if bits >> 32 == 0xffff || (bits >> 32 == 0 && bits > 1) {
        // Mapped, and the older compatible form. `::` and `::1` are neither.
        vec![at(96)]
    } else {
        Vec::new()
    }
}

/// Whether a plugin may reach this address: it is on the internet, whichever
/// way it is written, and neither of the machine nor in a network the machine
/// is directly connected to.
pub(crate) fn is_outside(address: IpAddr, own: &[Block]) -> bool {
    let address = address.to_canonical();
    let inner = inner(address).into_iter().map(IpAddr::V4);
    std::iter::once(address)
        .chain(inner)
        .all(|address| is_global(address) && !own.iter().any(|network| network.has(address)))
}

/// Whether the host of the server lets plugins go to this address in spite of
/// all that. It is compared as it is: whoever allows `10.0.0.5` did not allow
/// an IPv6 address with that inside.
pub(crate) fn is_allowed(address: SocketAddr, allowed: &[SocketAddr]) -> bool {
    allowed
        .iter()
        .any(|one| one.ip().to_canonical() == address.ip() && one.port() == address.port())
}

#[cfg(test)]
mod tests;
