//! Where a running server is reached.

use core::net::{Ipv4Addr, SocketAddr};

use super::Server;
use crate::local;

impl Server {
    /// The addresses the server listens on.
    #[must_use]
    pub fn local_addrs(&self) -> Vec<SocketAddr> {
        self.endpoints
            .iter()
            .filter_map(|endpoint| endpoint.local_addr().ok())
            .collect()
    }

    /// The loopback address a client on this host reaches the server by
    /// ([`local::loopback_address`]).
    ///
    /// A dual-stack socket says it is bound to `::` alone. It counts as
    /// `0.0.0.0` too, so that it is reached over `127.0.0.1`: a host or a
    /// container with IPv6 switched off lets a program bind `::` and has no
    /// `::1`.
    #[must_use]
    pub fn loopback_address(&self) -> Option<SocketAddr> {
        let mut listening = self.local_addrs();
        listening.extend(
            self.endpoints
                .iter()
                .filter(|endpoint| endpoint.is_dual_stack())
                .filter_map(|endpoint| endpoint.local_addr().ok())
                .map(|address| SocketAddr::from((Ipv4Addr::UNSPECIFIED, address.port()))),
        );
        local::loopback_address(&listening)
    }
}
