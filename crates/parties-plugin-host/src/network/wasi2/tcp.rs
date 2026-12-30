//! TCP in WASI 0.2.

use std::task::Poll;

use async_trait::async_trait;
use wasmtime::component::Resource;
use wasmtime_wasi::p2::bindings::sockets::network::{
    ErrorCode, IpAddressFamily, IpSocketAddress, Network as Handle,
};
use wasmtime_wasi::p2::bindings::sockets::tcp::{self, ShutdownType};
use wasmtime_wasi::p2::bindings::sockets::tcp_create_socket;
use wasmtime_wasi::p2::{
    DynInputStream, DynOutputStream, DynPollable, Pollable, SocketResult, subscribe,
};

use super::{Step, Steps, family, fixed, no_waiting, older_family, ours, refused};
use crate::network::NetworkView;
use crate::network::streams::{Input, Output, OutputEnd};
use crate::network::tcp::{Listening, Tcp};

type TcpSocket = Resource<tcp::TcpSocket>;
type Streams = (Resource<DynInputStream>, Resource<DynOutputStream>);

struct OlderTcp {
    tcp: Tcp,
    steps: Steps,
    listening: Option<Listening>,
    streams: Option<(Input, OutputEnd)>,
}

impl OlderTcp {
    fn new(tcp: Tcp) -> Self {
        Self {
            tcp,
            steps: Steps::default(),
            listening: None,
            streams: None,
        }
    }

    fn streams(&mut self) -> SocketResult<(DynInputStream, DynOutputStream)> {
        let input = Input::new(self.tcp.receive().map_err(refused)?);
        let (output, end) = Output::new(self.tcp.send().map_err(refused)?);
        self.streams = Some((input.clone(), end));
        Ok((Box::new(input), Box::new(output)))
    }
}

#[async_trait]
impl Pollable for OlderTcp {
    async fn ready(&mut self) {
        std::future::poll_fn(|context| match (self.steps.0, &mut self.listening) {
            (Some(Step::Connect), _) => self.tcp.poll_connected(context),
            (None, Some(listening)) => listening.poll_ready(context),
            _ => Poll::Ready(()),
        })
        .await;
    }
}

impl NetworkView<'_> {
    fn older_tcp(&mut self, socket: &TcpSocket) -> SocketResult<&mut OlderTcp> {
        Ok(self.table.get_mut(&ours(socket))?)
    }

    fn keep_streams(
        &mut self,
        socket: &Resource<OlderTcp>,
        (input, output): (DynInputStream, DynOutputStream),
    ) -> SocketResult<Streams> {
        let input = self.table.push_child(input, socket)?;
        let output = self.table.push_child(output, socket)?;
        Ok((input, output))
    }
}

impl tcp_create_socket::Host for NetworkView<'_> {
    fn create_tcp_socket(&mut self, address_family: IpAddressFamily) -> SocketResult<TcpSocket> {
        let socket = Tcp::new(self.reach, family(address_family)).map_err(refused)?;
        Ok(ours(&self.table.push(OlderTcp::new(socket))?))
    }
}

impl tcp::Host for NetworkView<'_> {}

impl tcp::HostTcpSocket for NetworkView<'_> {
    async fn start_bind(
        &mut self,
        socket: TcpSocket,
        network: Resource<Handle>,
        address: IpSocketAddress,
    ) -> SocketResult<()> {
        self.table.get(&network)?;
        let socket = self.older_tcp(&socket)?;
        socket.steps.none()?;
        socket.tcp.bind(address.into()).map_err(refused)?;
        socket.steps.0 = Some(Step::Bind);
        Ok(())
    }

    fn finish_bind(&mut self, socket: TcpSocket) -> SocketResult<()> {
        self.older_tcp(&socket)?.steps.finish(Step::Bind)
    }

    fn start_connect(
        &mut self,
        socket: TcpSocket,
        network: Resource<Handle>,
        address: IpSocketAddress,
    ) -> SocketResult<()> {
        self.table.get(&network)?;
        let socket = self.older_tcp(&socket)?;
        socket.steps.none()?;
        socket.tcp.start_connect(address.into()).map_err(refused)?;
        socket.steps.0 = Some(Step::Connect);
        Ok(())
    }

    fn finish_connect(&mut self, socket: TcpSocket) -> SocketResult<Streams> {
        let ours = ours(&socket);
        let socket = self.older_tcp(&socket)?;
        socket.steps.is(Step::Connect)?;
        let Poll::Ready(connected) = socket.tcp.poll_connect(&mut no_waiting()) else {
            return Err(ErrorCode::WouldBlock.into());
        };
        socket.steps.finish(Step::Connect)?;
        connected.map_err(refused)?;
        let streams = socket.streams()?;
        self.keep_streams(&ours, streams)
    }

    async fn start_listen(&mut self, socket: TcpSocket) -> SocketResult<()> {
        let socket = self.older_tcp(&socket)?;
        socket.steps.none()?;
        if !socket.tcp.is_bound() {
            return Err(ErrorCode::InvalidState.into());
        }
        socket.listening = Some(socket.tcp.listen().map_err(refused)?);
        socket.steps.0 = Some(Step::Listen);
        Ok(())
    }

    fn finish_listen(&mut self, socket: TcpSocket) -> SocketResult<()> {
        self.older_tcp(&socket)?.steps.finish(Step::Listen)
    }

    fn accept(
        &mut self,
        socket: TcpSocket,
    ) -> SocketResult<(
        TcpSocket,
        Resource<DynInputStream>,
        Resource<DynOutputStream>,
    )> {
        let listening = self.older_tcp(&socket)?.listening.as_mut();
        let listening = listening.ok_or(ErrorCode::InvalidState)?;
        let Poll::Ready(came) = listening.poll_accept(&mut no_waiting()) else {
            return Err(ErrorCode::WouldBlock.into());
        };
        let mut came = OlderTcp::new(came);
        let streams = came.streams()?;
        let came = self.table.push(came)?;
        let (input, output) = self.keep_streams(&came, streams)?;
        Ok((ours(&came), input, output))
    }

    fn local_address(&mut self, socket: TcpSocket) -> SocketResult<IpSocketAddress> {
        let address = self.older_tcp(&socket)?.tcp.local_address();
        Ok(address.map_err(refused)?.into())
    }

    fn remote_address(&mut self, socket: TcpSocket) -> SocketResult<IpSocketAddress> {
        let address = self.older_tcp(&socket)?.tcp.remote_address();
        Ok(address.map_err(refused)?.into())
    }

    fn is_listening(&mut self, socket: TcpSocket) -> wasmtime::Result<bool> {
        Ok(self.older_tcp(&socket)?.tcp.is_listening())
    }

    fn address_family(&mut self, socket: TcpSocket) -> wasmtime::Result<IpAddressFamily> {
        Ok(older_family(self.older_tcp(&socket)?.tcp.family))
    }

    fn set_listen_backlog_size(&mut self, socket: TcpSocket, value: u64) -> SocketResult<()> {
        let socket = self.older_tcp(&socket)?;
        socket.tcp.set_backlog(value).map_err(refused)
    }

    fn keep_alive_enabled(&mut self, socket: TcpSocket) -> SocketResult<bool> {
        Ok(self.older_tcp(&socket)?.tcp.keeps_alive())
    }

    fn set_keep_alive_enabled(&mut self, socket: TcpSocket, value: bool) -> SocketResult<()> {
        let socket = self.older_tcp(&socket)?;
        socket.tcp.keep_alive(value).map_err(refused)
    }

    fn keep_alive_idle_time(&mut self, _socket: TcpSocket) -> SocketResult<u64> {
        fixed()
    }

    fn set_keep_alive_idle_time(&mut self, _: TcpSocket, _: u64) -> SocketResult<()> {
        fixed()
    }

    fn keep_alive_interval(&mut self, _socket: TcpSocket) -> SocketResult<u64> {
        fixed()
    }

    fn set_keep_alive_interval(&mut self, _: TcpSocket, _: u64) -> SocketResult<()> {
        fixed()
    }

    fn keep_alive_count(&mut self, _socket: TcpSocket) -> SocketResult<u32> {
        fixed()
    }

    fn set_keep_alive_count(&mut self, _: TcpSocket, _: u32) -> SocketResult<()> {
        fixed()
    }

    fn hop_limit(&mut self, _socket: TcpSocket) -> SocketResult<u8> {
        fixed()
    }

    fn set_hop_limit(&mut self, _: TcpSocket, _: u8) -> SocketResult<()> {
        fixed()
    }

    fn receive_buffer_size(&mut self, _socket: TcpSocket) -> SocketResult<u64> {
        fixed()
    }

    fn set_receive_buffer_size(&mut self, _: TcpSocket, _: u64) -> SocketResult<()> {
        fixed()
    }

    fn send_buffer_size(&mut self, _socket: TcpSocket) -> SocketResult<u64> {
        fixed()
    }

    fn set_send_buffer_size(&mut self, _: TcpSocket, _: u64) -> SocketResult<()> {
        fixed()
    }

    fn subscribe(&mut self, socket: TcpSocket) -> wasmtime::Result<Resource<DynPollable>> {
        subscribe(self.table, ours::<_, OlderTcp>(&socket))
    }

    fn shutdown(&mut self, socket: TcpSocket, how: ShutdownType) -> SocketResult<()> {
        let streams = self.older_tcp(&socket)?.streams.as_ref();
        let (input, output) = streams.ok_or(ErrorCode::InvalidState)?;
        if matches!(how, ShutdownType::Receive | ShutdownType::Both) {
            input.close();
        }
        if matches!(how, ShutdownType::Send | ShutdownType::Both) {
            output.close();
        }
        Ok(())
    }

    fn drop(&mut self, socket: TcpSocket) -> wasmtime::Result<()> {
        self.table.delete(ours::<_, OlderTcp>(&socket))?;
        Ok(())
    }
}
