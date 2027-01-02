//! What the admission counts by: one address, or a /64 of IPv6.

use core::net::IpAddr;

/// The key of an address: IPv4 as it is, IPv6 by its /64, an IPv4 address
/// mapped into IPv6 as IPv4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AddressKey {
    /// An IPv4 address.
    V4([u8; 4]),
    /// The first 64 bits of an IPv6 address.
    V6([u8; 8]),
}

impl AddressKey {
    /// The key of an address.
    #[must_use]
    pub fn of(address: IpAddr) -> Self {
        match address {
            IpAddr::V4(v4) => Self::V4(v4.octets()),
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => Self::V4(v4.octets()),
                None => {
                    let octets = v6.octets();
                    let mut prefix = [0; 8];
                    prefix.copy_from_slice(&octets[..8]);
                    Self::V6(prefix)
                }
            },
        }
    }

    /// The address range as text, for the audit log.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::V4(octets) => IpAddr::from(*octets).to_string(),
            Self::V6(prefix) => {
                let mut octets = [0; 16];
                octets[..8].copy_from_slice(prefix);
                format!("{}/64", IpAddr::from(octets))
            }
        }
    }
}
