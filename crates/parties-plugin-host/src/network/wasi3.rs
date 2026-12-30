//! `wasi:sockets` 0.3. The types of the interface are those of wasmtime-wasi,
//! and what stands behind their numbers is ours.

use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};

use bytes::BytesMut;
use tokio::sync::oneshot;
use wasmtime::component::{
    Access, Accessor, Destination, FutureReader, Linker, Resource, Source, StreamConsumer,
    StreamProducer, StreamReader, StreamResult,
};
use wasmtime::{AsContextMut, StoreContextMut};
use wasmtime_wasi::p3::bindings::sockets::ip_name_lookup::{self, ErrorCode as LookupError};
use wasmtime_wasi::p3::bindings::sockets::types::{
    self, Duration, ErrorCode, HostTcpSocket, HostTcpSocketWithStore, HostUdpSocket,
    HostUdpSocketWithStore, IpAddress, IpAddressFamily, IpSocketAddress,
};
use wasmtime_wasi::p3::sockets::{SocketError, SocketResult};

use super::errors::{Fault, newer, newer_lookup};
use super::tcp::{Listening, Receiving, Sending, Tcp};
use super::udp::Udp;
use super::{Family, Network, NetworkView};
use crate::limits::NETWORK_STEP;
use crate::pause::Pause;
use crate::plugin::Plugin;

type TcpSocket = Resource<types::TcpSocket>;
type UdpSocket = Resource<types::UdpSocket>;
type Done = FutureReader<Result<(), ErrorCode>>;

/// Gives a component this version of the interface.
pub(crate) fn add_to_linker(linker: &mut Linker<Plugin>) -> wasmtime::Result<()> {
    types::add_to_linker::<_, Network>(linker, Plugin::network)?;
    ip_name_lookup::add_to_linker::<_, Network>(linker, Plugin::network)
}

fn refused(fault: Fault) -> SocketError {
    newer(&fault).into()
}

fn family(family: IpAddressFamily) -> Family {
    match family {
        IpAddressFamily::Ipv4 => Family::V4,
        IpAddressFamily::Ipv6 => Family::V6,
    }
}

fn newer_family(family: Family) -> IpAddressFamily {
    match family {
        Family::V4 => IpAddressFamily::Ipv4,
        Family::V6 => IpAddressFamily::Ipv6,
    }
}

impl NetworkView<'_> {
    fn tcp(&mut self, socket: &TcpSocket) -> SocketResult<&mut Tcp> {
        let ours = Resource::<Tcp>::new_borrow(socket.rep());
        self.table.get_mut(&ours).map_err(SocketError::trap)
    }

    fn udp(&mut self, socket: &UdpSocket) -> SocketResult<Arc<Udp>> {
        let ours = Resource::<Arc<Udp>>::new_borrow(socket.rep());
        let udp = self.table.get(&ours).map_err(SocketError::trap)?;
        Ok(Arc::clone(udp))
    }

    fn keep(&mut self, socket: Tcp) -> wasmtime::Result<TcpSocket> {
        let ours = self.table.push(socket)?;
        Ok(Resource::new_own(ours.rep()))
    }
}

impl types::Host for NetworkView<'_> {
    fn convert_error_code(&mut self, error: SocketError) -> wasmtime::Result<ErrorCode> {
        error.downcast()
    }
}

/// What the end of a stream tells whoever waits for it.
struct Ending(Option<oneshot::Sender<Result<(), ErrorCode>>>);

impl Ending {
    fn tell(&mut self, result: Result<(), ErrorCode>) {
        if let Some(waiting) = self.0.take() {
            // The plugin may have dropped the other side.
            let _ = waiting.send(result);
        }
    }
}

impl Drop for Ending {
    fn drop(&mut self) {
        self.tell(Ok(()));
    }
}

/// What a stream answers that has nothing yet.
fn waits(finish: bool) -> Poll<wasmtime::Result<StreamResult>> {
    if finish {
        Poll::Ready(Ok(StreamResult::Cancelled))
    } else {
        Poll::Pending
    }
}

/// The bytes that come, for the plugin.
struct Incoming {
    receiving: Receiving,
    ending: Ending,
}

impl<D> StreamProducer<D> for Incoming {
    type Item = u8;
    type Buffer = BytesMut;

    fn poll_produce<'a>(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        mut store: StoreContextMut<'a, D>,
        destination: Destination<'a, u8, BytesMut>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        // Whoever reads nothing asks whether there is something.
        if destination.remaining(store.as_context_mut()) == Some(0) {
            return match self.receiving.poll_ready(context) {
                Poll::Ready(()) => Poll::Ready(Ok(StreamResult::Completed)),
                Poll::Pending => waits(finish),
            };
        }
        let mut destination = destination.as_direct(store, NETWORK_STEP);
        let read = self.receiving.poll_read(context, destination.remaining());
        let result = match read {
            Poll::Pending => return waits(finish),
            Poll::Ready(Ok(0)) => StreamResult::Dropped,
            Poll::Ready(Ok(read)) => {
                destination.mark_written(read);
                StreamResult::Completed
            }
            Poll::Ready(Err(error)) => {
                self.ending.tell(Err(newer(&error.into())));
                StreamResult::Dropped
            }
        };
        Poll::Ready(Ok(result))
    }
}

/// The bytes the plugin sends.
struct Outgoing {
    sending: Sending,
    pause: Pause,
    ending: Ending,
    /// The plugin waits for more of its bytes to be taken.
    has_more: bool,
}

impl Drop for Outgoing {
    /// The run is over in the middle of a write. The other side has to see that
    /// something is missing.
    fn drop(&mut self) {
        if self.has_more {
            self.sending.give_up();
        }
    }
}

impl<D> StreamConsumer<D> for Outgoing {
    type Item = u8;

    fn poll_consume(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        store: StoreContextMut<'_, D>,
        source: Source<'_, u8>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        let mut source = source.as_direct(store);
        // What the plugin takes back is its own again.
        self.has_more = !finish && !source.remaining().is_empty();
        if self.pause.poll(context).is_pending() {
            return waits(finish);
        }
        if source.remaining().is_empty() {
            return match self.sending.poll_ready(context) {
                Poll::Ready(()) => Poll::Ready(Ok(StreamResult::Completed)),
                Poll::Pending => waits(finish),
            };
        }
        let result = match self.sending.poll_write(context, source.remaining()) {
            Poll::Pending => return waits(finish),
            Poll::Ready(Ok(written)) => {
                source.mark_read(written);
                self.has_more = false;
                self.pause.after_step();
                StreamResult::Completed
            }
            Poll::Ready(Err(error)) => {
                self.ending.tell(Err(newer(&error.into())));
                StreamResult::Dropped
            }
        };
        Poll::Ready(Ok(result))
    }
}

/// Those who come in, one at a time.
struct Visitors(Listening);

impl StreamProducer<Plugin> for Visitors {
    type Item = TcpSocket;
    type Buffer = Option<TcpSocket>;

    fn poll_produce<'a>(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        mut store: StoreContextMut<'a, Plugin>,
        mut destination: Destination<'a, TcpSocket, Option<TcpSocket>>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        if destination.remaining(store.as_context_mut()) == Some(0) {
            return match self.0.poll_ready(context) {
                Poll::Ready(()) => Poll::Ready(Ok(StreamResult::Completed)),
                Poll::Pending => waits(finish),
            };
        }
        let Poll::Ready(socket) = self.0.poll_accept(context) else {
            return waits(finish);
        };
        let socket = store.data_mut().network().keep(socket)?;
        destination.set_buffer(Some(socket));
        Poll::Ready(Ok(StreamResult::Completed))
    }
}

impl HostTcpSocketWithStore<Plugin> for Network {
    async fn connect(
        store: &Accessor<Plugin, Self>,
        socket: TcpSocket,
        remote_address: IpSocketAddress,
    ) -> SocketResult<()> {
        store.with(|mut store| {
            let mut network = store.get();
            let socket = network.tcp(&socket)?;
            socket.start_connect(remote_address.into()).map_err(refused)
        })?;
        std::future::poll_fn(|context| {
            store.with(|mut store| {
                let mut network = store.get();
                let connected = ready!(network.tcp(&socket)?.poll_connect(context));
                Poll::Ready(connected.map_err(refused))
            })
        })
        .await
    }

    async fn listen(
        mut store: Access<'_, Plugin, Self>,
        socket: TcpSocket,
    ) -> SocketResult<StreamReader<TcpSocket>> {
        let listening = store.get().tcp(&socket)?.listen().map_err(refused)?;
        StreamReader::new(&mut store, Visitors(listening)).map_err(SocketError::trap)
    }

    fn send(
        mut store: Access<'_, Plugin, Self>,
        socket: TcpSocket,
        mut data: StreamReader<u8>,
    ) -> wasmtime::Result<Done> {
        let (sender, result) = oneshot::channel();
        let mut ending = Ending(Some(sender));
        match store.get().tcp(&socket).map(Tcp::send) {
            Ok(Ok(sending)) => {
                let outgoing = Outgoing {
                    sending,
                    pause: Pause::default(),
                    ending,
                    has_more: false,
                };
                data.pipe(&mut store, outgoing)?;
            }
            Ok(Err(fault)) => {
                data.close(&mut store)?;
                ending.tell(Err(newer(&fault)));
            }
            Err(trap) => return Err(trap.into()),
        }
        FutureReader::new(&mut store, result)
    }

    fn receive(
        mut store: Access<'_, Plugin, Self>,
        socket: TcpSocket,
    ) -> wasmtime::Result<(StreamReader<u8>, Done)> {
        let (sender, result) = oneshot::channel();
        let mut ending = Ending(Some(sender));
        let bytes = match store.get().tcp(&socket).map(Tcp::receive) {
            Ok(Ok(receiving)) => StreamReader::new(&mut store, Incoming { receiving, ending })?,
            Ok(Err(fault)) => {
                ending.tell(Err(newer(&fault)));
                StreamReader::new(&mut store, std::iter::empty())?
            }
            Err(trap) => return Err(trap.into()),
        };
        Ok((bytes, FutureReader::new(&mut store, result)?))
    }
}

/// What a plugin cannot change: how many machines a packet passes, and how
/// much of it the system keeps.
fn fixed<T>() -> SocketResult<T> {
    Err(refused(Fault::NotSupported))
}

impl HostTcpSocket for NetworkView<'_> {
    async fn bind(&mut self, socket: TcpSocket, address: IpSocketAddress) -> SocketResult<()> {
        self.tcp(&socket)?.bind(address.into()).map_err(refused)
    }

    fn create(&mut self, address_family: IpAddressFamily) -> SocketResult<TcpSocket> {
        let socket = Tcp::new(self.reach, family(address_family)).map_err(refused)?;
        self.keep(socket).map_err(SocketError::trap)
    }

    fn get_local_address(&mut self, socket: TcpSocket) -> SocketResult<IpSocketAddress> {
        let address = self.tcp(&socket)?.local_address().map_err(refused)?;
        Ok(address.into())
    }

    fn get_remote_address(&mut self, socket: TcpSocket) -> SocketResult<IpSocketAddress> {
        let address = self.tcp(&socket)?.remote_address().map_err(refused)?;
        Ok(address.into())
    }

    fn get_is_listening(&mut self, socket: TcpSocket) -> wasmtime::Result<bool> {
        Ok(self.tcp(&socket)?.is_listening())
    }

    fn get_address_family(&mut self, socket: TcpSocket) -> wasmtime::Result<IpAddressFamily> {
        Ok(newer_family(self.tcp(&socket)?.family))
    }

    fn set_listen_backlog_size(&mut self, socket: TcpSocket, value: u64) -> SocketResult<()> {
        self.tcp(&socket)?.set_backlog(value).map_err(refused)
    }

    fn get_keep_alive_enabled(&mut self, socket: TcpSocket) -> SocketResult<bool> {
        Ok(self.tcp(&socket)?.keeps_alive())
    }

    fn set_keep_alive_enabled(&mut self, socket: TcpSocket, value: bool) -> SocketResult<()> {
        self.tcp(&socket)?.keep_alive(value).map_err(refused)
    }

    fn get_keep_alive_idle_time(&mut self, _socket: TcpSocket) -> SocketResult<Duration> {
        fixed()
    }

    fn set_keep_alive_idle_time(&mut self, _: TcpSocket, _: Duration) -> SocketResult<()> {
        fixed()
    }

    fn get_keep_alive_interval(&mut self, _socket: TcpSocket) -> SocketResult<Duration> {
        fixed()
    }

    fn set_keep_alive_interval(&mut self, _: TcpSocket, _: Duration) -> SocketResult<()> {
        fixed()
    }

    fn get_keep_alive_count(&mut self, _socket: TcpSocket) -> SocketResult<u32> {
        fixed()
    }

    fn set_keep_alive_count(&mut self, _: TcpSocket, _: u32) -> SocketResult<()> {
        fixed()
    }

    fn get_hop_limit(&mut self, _socket: TcpSocket) -> SocketResult<u8> {
        fixed()
    }

    fn set_hop_limit(&mut self, _: TcpSocket, _: u8) -> SocketResult<()> {
        fixed()
    }

    fn get_receive_buffer_size(&mut self, _socket: TcpSocket) -> SocketResult<u64> {
        fixed()
    }

    fn set_receive_buffer_size(&mut self, _: TcpSocket, _: u64) -> SocketResult<()> {
        fixed()
    }

    fn get_send_buffer_size(&mut self, _socket: TcpSocket) -> SocketResult<u64> {
        fixed()
    }

    fn set_send_buffer_size(&mut self, _: TcpSocket, _: u64) -> SocketResult<()> {
        fixed()
    }

    fn drop(&mut self, socket: TcpSocket) -> wasmtime::Result<()> {
        self.table.delete(Resource::<Tcp>::new_own(socket.rep()))?;
        Ok(())
    }
}

fn udp(store: &Accessor<Plugin, Network>, socket: &UdpSocket) -> SocketResult<Arc<Udp>> {
    store.with(|mut store| store.get().udp(socket))
}

impl HostUdpSocketWithStore<Plugin> for Network {
    async fn send(
        store: &Accessor<Plugin, Self>,
        socket: UdpSocket,
        data: Vec<u8>,
        remote_address: Option<IpSocketAddress>,
    ) -> SocketResult<()> {
        let to = remote_address.map(SocketAddr::from);
        let sent = udp(store, &socket)?.send(&data, to).await;
        sent.map_err(refused)
    }

    async fn receive(
        store: &Accessor<Plugin, Self>,
        socket: UdpSocket,
    ) -> SocketResult<(Vec<u8>, IpSocketAddress)> {
        let received = udp(store, &socket)?.receive().await;
        let (data, from) = received.map_err(refused)?;
        Ok((data, from.into()))
    }
}

impl HostUdpSocket for NetworkView<'_> {
    async fn bind(&mut self, socket: UdpSocket, address: IpSocketAddress) -> SocketResult<()> {
        self.udp(&socket)?.bind(address.into()).map_err(refused)
    }

    async fn connect(&mut self, socket: UdpSocket, peer: IpSocketAddress) -> SocketResult<()> {
        let connected = self.udp(&socket)?.connect(Some(peer.into()));
        connected.map_err(refused)
    }

    async fn create(&mut self, address_family: IpAddressFamily) -> SocketResult<UdpSocket> {
        let socket = Udp::new(self.reach, family(address_family)).map_err(refused)?;
        let ours = self.table.push(Arc::new(socket));
        Ok(Resource::new_own(ours.map_err(SocketError::trap)?.rep()))
    }

    fn disconnect(&mut self, socket: UdpSocket) -> SocketResult<()> {
        let socket = self.udp(&socket)?;
        socket.remote_address().map_err(refused)?;
        socket.connect(None).map_err(refused)
    }

    fn get_local_address(&mut self, socket: UdpSocket) -> SocketResult<IpSocketAddress> {
        let address = self.udp(&socket)?.local_address().map_err(refused)?;
        Ok(address.into())
    }

    fn get_remote_address(&mut self, socket: UdpSocket) -> SocketResult<IpSocketAddress> {
        let address = self.udp(&socket)?.remote_address().map_err(refused)?;
        Ok(address.into())
    }

    fn get_address_family(&mut self, socket: UdpSocket) -> wasmtime::Result<IpAddressFamily> {
        Ok(newer_family(self.udp(&socket)?.family))
    }

    fn get_unicast_hop_limit(&mut self, _socket: UdpSocket) -> SocketResult<u8> {
        fixed()
    }

    fn set_unicast_hop_limit(&mut self, _: UdpSocket, _: u8) -> SocketResult<()> {
        fixed()
    }

    fn get_receive_buffer_size(&mut self, _socket: UdpSocket) -> SocketResult<u64> {
        fixed()
    }

    fn set_receive_buffer_size(&mut self, _: UdpSocket, _: u64) -> SocketResult<()> {
        fixed()
    }

    fn get_send_buffer_size(&mut self, _socket: UdpSocket) -> SocketResult<u64> {
        fixed()
    }

    fn set_send_buffer_size(&mut self, _: UdpSocket, _: u64) -> SocketResult<()> {
        fixed()
    }

    fn drop(&mut self, socket: UdpSocket) -> wasmtime::Result<()> {
        let ours = Resource::<Arc<Udp>>::new_own(socket.rep());
        self.table.delete(ours)?;
        Ok(())
    }
}

impl ip_name_lookup::Host for NetworkView<'_> {}

impl ip_name_lookup::HostWithStore<Plugin> for Network {
    async fn resolve_addresses(
        store: &Accessor<Plugin, Self>,
        name: String,
    ) -> wasmtime::Result<Result<Vec<IpAddress>, LookupError>> {
        let reach = store.with(|mut store| Arc::clone(store.get().reach));
        let found = reach.look_up(&name).await;
        let found = found.map(|addresses| addresses.into_iter().map(Into::into).collect());
        Ok(found.map_err(|fault| newer_lookup(&fault)))
    }
}
