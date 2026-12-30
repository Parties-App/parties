//! Tries to reach something, in both versions of WASI.

use std::net::{TcpListener, TcpStream, ToSocketAddrs, UdpSocket};

use crate::bindings::wasi::sockets::ip_name_lookup::resolve_addresses;
use crate::bindings::wasi::sockets::types::{
    IpAddressFamily, IpSocketAddress, Ipv4SocketAddress, TcpSocket, UdpSocket as NewUdpSocket,
};
use crate::told;

pub async fn reach(words: &[&str]) -> String {
    let kind = |error: std::io::Error| error.kind();
    match words {
        ["2", "tcp", address] => told(TcpStream::connect(address).map(|_| "").map_err(kind)),
        ["2", "listen", address] => told(TcpListener::bind(address).map(|_| "").map_err(kind)),
        ["2", "udp", address] => told(UdpSocket::bind(address).map(|_| "").map_err(kind)),
        ["2", "look-up", name] => {
            let found = (*name, 80).to_socket_addrs();
            told(found.map(|found| found.count()).map_err(kind))
        }
        ["3", "tcp", port] => told(tcp(crate::number(port) as u16, false).await.map(|()| "")),
        ["3", "listen", port] => told(tcp(crate::number(port) as u16, true).await.map(|()| "")),
        ["3", "udp", port] => told(udp(crate::number(port) as u16).await.map(|()| "")),
        ["3", "look-up", name] => told(
            resolve_addresses((*name).to_owned())
                .await
                .map(|found| found.len()),
        ),
        _ => format!("there is no way to {words:?}"),
    }
}

/// The machine itself, where the test has something that listens.
fn local(port: u16) -> IpSocketAddress {
    IpSocketAddress::Ipv4(Ipv4SocketAddress {
        port,
        address: (127, 0, 0, 1),
    })
}

type Tried = Result<(), crate::bindings::wasi::sockets::types::ErrorCode>;

async fn tcp(port: u16, listen: bool) -> Tried {
    let socket = TcpSocket::create(IpAddressFamily::Ipv4)?;
    if listen {
        socket.bind(local(port))?;
        socket.listen().map(drop)
    } else {
        socket.connect(local(port)).await
    }
}

async fn udp(port: u16) -> Tried {
    let socket = NewUdpSocket::create(IpAddressFamily::Ipv4)?;
    socket.bind(local(0))?;
    socket.send(b"out".to_vec(), Some(local(port))).await
}
