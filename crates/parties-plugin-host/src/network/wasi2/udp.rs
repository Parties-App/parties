//! UDP in WASI 0.2.

use std::net::SocketAddr;
use std::sync::Arc;

use async_trait::async_trait;
use wasmtime::component::Resource;
use wasmtime_wasi::p2::bindings::sockets::network::{
    ErrorCode, IpAddressFamily, IpSocketAddress, Network as Handle,
};
use wasmtime_wasi::p2::bindings::sockets::{udp, udp_create_socket};
use wasmtime_wasi::p2::{DynPollable, Pollable, SocketError, SocketResult, subscribe};

use super::{Step, Steps, family, fixed, older_family, ours, refused};
use crate::limits::MAX_DATAGRAMS;
use crate::network::NetworkView;
use crate::network::udp::Udp;

type UdpSocket = Resource<udp::UdpSocket>;

struct OlderUdp {
    udp: Arc<Udp>,
    steps: Steps,
}

#[async_trait]
impl Pollable for OlderUdp {
    async fn ready(&mut self) {}
}

struct Incoming(Arc<Udp>);

#[async_trait]
impl Pollable for Incoming {
    async fn ready(&mut self) {
        self.0.ready_to_receive().await;
    }
}

struct Outgoing {
    udp: Arc<Udp>,
    /// How many the plugin may send now.
    permitted: usize,
}

#[async_trait]
impl Pollable for Outgoing {
    async fn ready(&mut self) {
        self.udp.ready_to_send().await;
    }
}

impl NetworkView<'_> {
    fn older_udp(&mut self, socket: &UdpSocket) -> SocketResult<&mut OlderUdp> {
        Ok(self.table.get_mut(&ours(socket))?)
    }
}

impl udp_create_socket::Host for NetworkView<'_> {
    async fn create_udp_socket(
        &mut self,
        address_family: IpAddressFamily,
    ) -> SocketResult<UdpSocket> {
        let udp = Udp::new(self.reach, family(address_family)).map_err(refused)?;
        let socket = OlderUdp {
            udp: Arc::new(udp),
            steps: Steps::default(),
        };
        Ok(ours(&self.table.push(socket)?))
    }
}

impl udp::Host for NetworkView<'_> {}

impl udp::HostUdpSocket for NetworkView<'_> {
    async fn start_bind(
        &mut self,
        socket: UdpSocket,
        network: Resource<Handle>,
        address: IpSocketAddress,
    ) -> SocketResult<()> {
        self.table.get(&network)?;
        let socket = self.older_udp(&socket)?;
        socket.steps.none()?;
        socket.udp.bind(address.into()).map_err(refused)?;
        socket.steps.0 = Some(Step::Bind);
        Ok(())
    }

    fn finish_bind(&mut self, socket: UdpSocket) -> SocketResult<()> {
        self.older_udp(&socket)?.steps.finish(Step::Bind)
    }

    async fn stream(
        &mut self,
        socket: UdpSocket,
        remote_address: Option<IpSocketAddress>,
    ) -> SocketResult<(
        Resource<udp::IncomingDatagramStream>,
        Resource<udp::OutgoingDatagramStream>,
    )> {
        let own = ours::<_, OlderUdp>(&socket);
        let mut children = self.table.iter_children(&own)?;
        let is_stream = children.any(|child| child.is::<Incoming>() || child.is::<Outgoing>());
        drop(children);
        if is_stream {
            let error = wasmtime::Error::msg("the streams of the socket are still there");
            return Err(SocketError::trap(error));
        }
        let udp = Arc::clone(&self.older_udp(&socket)?.udp);
        if !udp.is_bound() {
            return Err(ErrorCode::InvalidState.into());
        }
        let peer = remote_address.map(SocketAddr::from);
        udp.connect(peer).map_err(refused)?;
        let incoming = self.table.push_child(Incoming(Arc::clone(&udp)), &own)?;
        let outgoing = Outgoing { udp, permitted: 0 };
        let outgoing = self.table.push_child(outgoing, &own)?;
        Ok((ours(&incoming), ours(&outgoing)))
    }

    fn local_address(&mut self, socket: UdpSocket) -> SocketResult<IpSocketAddress> {
        let address = self.older_udp(&socket)?.udp.local_address();
        Ok(address.map_err(refused)?.into())
    }

    fn remote_address(&mut self, socket: UdpSocket) -> SocketResult<IpSocketAddress> {
        let address = self.older_udp(&socket)?.udp.remote_address();
        Ok(address.map_err(refused)?.into())
    }

    fn address_family(&mut self, socket: UdpSocket) -> wasmtime::Result<IpAddressFamily> {
        Ok(older_family(self.older_udp(&socket)?.udp.family))
    }

    fn unicast_hop_limit(&mut self, _socket: UdpSocket) -> SocketResult<u8> {
        fixed()
    }

    fn set_unicast_hop_limit(&mut self, _: UdpSocket, _: u8) -> SocketResult<()> {
        fixed()
    }

    fn receive_buffer_size(&mut self, _socket: UdpSocket) -> SocketResult<u64> {
        fixed()
    }

    fn set_receive_buffer_size(&mut self, _: UdpSocket, _: u64) -> SocketResult<()> {
        fixed()
    }

    fn send_buffer_size(&mut self, _socket: UdpSocket) -> SocketResult<u64> {
        fixed()
    }

    fn set_send_buffer_size(&mut self, _: UdpSocket, _: u64) -> SocketResult<()> {
        fixed()
    }

    fn subscribe(&mut self, socket: UdpSocket) -> wasmtime::Result<Resource<DynPollable>> {
        subscribe(self.table, ours::<_, OlderUdp>(&socket))
    }

    fn drop(&mut self, socket: UdpSocket) -> wasmtime::Result<()> {
        self.table.delete(ours::<_, OlderUdp>(&socket))?;
        Ok(())
    }
}

type IncomingStream = Resource<udp::IncomingDatagramStream>;
type OutgoingStream = Resource<udp::OutgoingDatagramStream>;

impl udp::HostIncomingDatagramStream for NetworkView<'_> {
    fn receive(
        &mut self,
        stream: IncomingStream,
        max_results: u64,
    ) -> SocketResult<Vec<udp::IncomingDatagram>> {
        let incoming = self.table.get(&ours::<_, Incoming>(&stream))?;
        let most =
            usize::try_from(max_results).map_or(MAX_DATAGRAMS, |most| most.min(MAX_DATAGRAMS));
        let came = incoming.0.try_receive(most).map_err(refused)?;
        let came = came.into_iter().map(|(data, from)| udp::IncomingDatagram {
            data,
            remote_address: from.into(),
        });
        Ok(came.collect())
    }

    fn subscribe(&mut self, stream: IncomingStream) -> wasmtime::Result<Resource<DynPollable>> {
        subscribe(self.table, ours::<_, Incoming>(&stream))
    }

    fn drop(&mut self, stream: IncomingStream) -> wasmtime::Result<()> {
        self.table.delete(ours::<_, Incoming>(&stream))?;
        Ok(())
    }
}

impl udp::HostOutgoingDatagramStream for NetworkView<'_> {
    fn check_send(&mut self, stream: OutgoingStream) -> SocketResult<u64> {
        let outgoing = self.table.get_mut(&ours::<_, Outgoing>(&stream))?;
        // How many go shows when they are sent.
        outgoing.permitted = MAX_DATAGRAMS;
        Ok(MAX_DATAGRAMS as u64)
    }

    fn send(
        &mut self,
        stream: OutgoingStream,
        datagrams: Vec<udp::OutgoingDatagram>,
    ) -> SocketResult<u64> {
        let outgoing = self.table.get_mut(&ours::<_, Outgoing>(&stream))?;
        if datagrams.len() > std::mem::take(&mut outgoing.permitted) {
            let error = wasmtime::Error::msg("more datagrams were sent than was asked for");
            return Err(SocketError::trap(error));
        }
        let mut sent = 0;
        for datagram in datagrams {
            let to = datagram.remote_address.map(SocketAddr::from);
            match outgoing.udp.try_send(&datagram.data, to) {
                Ok(true) => sent += 1,
                Ok(false) => break,
                // The plugin hears of it when it sends the rest.
                Err(_) if sent > 0 => break,
                Err(fault) => return Err(refused(fault)),
            }
        }
        Ok(sent)
    }

    fn subscribe(&mut self, stream: OutgoingStream) -> wasmtime::Result<Resource<DynPollable>> {
        subscribe(self.table, ours::<_, Outgoing>(&stream))
    }

    async fn drop(&mut self, stream: OutgoingStream) -> wasmtime::Result<()> {
        self.table.delete(ours::<_, Outgoing>(&stream))?;
        Ok(())
    }
}
