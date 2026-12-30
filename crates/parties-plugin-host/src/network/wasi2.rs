//! `wasi:sockets` 0.2, which the standard library of Rust uses. Here nothing
//! waits: whoever has to is given something to wait for, and asks again.

use std::net::IpAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use async_trait::async_trait;
use wasmtime::component::{Linker, Resource};
use wasmtime_wasi::p2::bindings::sockets::network::{
    ErrorCode, IpAddress, IpAddressFamily, Network as Handle,
};
use wasmtime_wasi::p2::bindings::sockets::{self, instance_network, ip_name_lookup, network};
use wasmtime_wasi::p2::{DynPollable, Pollable, SocketError, SocketResult, subscribe};
use wasmtime_wasi::sockets::{WasiSockets, WasiSocketsView};

use super::errors::{Fault, older};
use super::{Family, Network, NetworkView};
use crate::plugin::Plugin;

mod tcp;
mod udp;

/// Gives a component this version of the interface.
pub(crate) fn add_to_linker(linker: &mut Linker<Plugin>) -> wasmtime::Result<()> {
    // These two are only a handle that stands for the network.
    let options = network::LinkOptions::default();
    network::add_to_linker::<_, WasiSockets>(linker, &options, Plugin::sockets)?;
    instance_network::add_to_linker::<_, WasiSockets>(linker, Plugin::sockets)?;
    ip_name_lookup::add_to_linker::<_, Network>(linker, Plugin::network)?;
    sockets::tcp::add_to_linker::<_, Network>(linker, Plugin::network)?;
    sockets::tcp_create_socket::add_to_linker::<_, Network>(linker, Plugin::network)?;
    sockets::udp::add_to_linker::<_, Network>(linker, Plugin::network)?;
    sockets::udp_create_socket::add_to_linker::<_, Network>(linker, Plugin::network)
}

fn refused(fault: Fault) -> SocketError {
    older(&fault).into()
}

fn no_waiting() -> Context<'static> {
    Context::from_waker(Waker::noop())
}

fn family(family: IpAddressFamily) -> Family {
    match family {
        IpAddressFamily::Ipv4 => Family::V4,
        IpAddressFamily::Ipv6 => Family::V6,
    }
}

fn older_family(family: Family) -> IpAddressFamily {
    match family {
        Family::V4 => IpAddressFamily::Ipv4,
        Family::V6 => IpAddressFamily::Ipv6,
    }
}

/// What was started and has to be finished by another call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Bind,
    Connect,
    Listen,
}

/// The step a socket is in.
#[derive(Default)]
struct Steps(Option<Step>);

impl Steps {
    fn none(&self) -> SocketResult<()> {
        match self.0 {
            Some(_) => Err(ErrorCode::ConcurrencyConflict.into()),
            None => Ok(()),
        }
    }

    fn is(&self, step: Step) -> SocketResult<()> {
        if self.0 == Some(step) {
            Ok(())
        } else {
            Err(ErrorCode::NotInProgress.into())
        }
    }

    fn finish(&mut self, step: Step) -> SocketResult<()> {
        self.is(step)?;
        self.0 = None;
        Ok(())
    }
}

type Found = Result<std::vec::IntoIter<IpAddr>, Fault>;

/// A name that is being looked up, and then what came of it.
enum Lookup {
    Underway(Pin<Box<dyn Future<Output = Found> + Send>>),
    Over(Found),
}

impl Lookup {
    fn poll(&mut self, context: &mut Context<'_>) -> Poll<&mut Found> {
        if let Self::Underway(lookup) = self {
            *self = Self::Over(std::task::ready!(lookup.as_mut().poll(context)));
        }
        match self {
            Self::Over(found) => Poll::Ready(found),
            Self::Underway(_) => Poll::Pending,
        }
    }
}

#[async_trait]
impl Pollable for Lookup {
    async fn ready(&mut self) {
        std::future::poll_fn(|context| self.poll(context).map(drop)).await;
    }
}

/// What stands behind a number of an interface of wasmtime-wasi.
fn ours<T: 'static, U: 'static>(theirs: &Resource<T>) -> Resource<U> {
    if theirs.owned() {
        Resource::new_own(theirs.rep())
    } else {
        Resource::new_borrow(theirs.rep())
    }
}

/// What a plugin cannot change: how many machines a packet passes, and how
/// much of it the system keeps.
fn fixed<T>() -> SocketResult<T> {
    Err(refused(Fault::NotSupported))
}

impl network::Host for NetworkView<'_> {
    fn convert_error_code(&mut self, error: SocketError) -> wasmtime::Result<ErrorCode> {
        error.downcast()
    }

    fn network_error_code(
        &mut self,
        error: Resource<wasmtime::Error>,
    ) -> wasmtime::Result<Option<ErrorCode>> {
        let error = self.table.get(&error)?;
        Ok(error.downcast_ref::<std::io::Error>().map(ErrorCode::from))
    }
}

impl network::HostNetwork for NetworkView<'_> {
    fn drop(&mut self, network: Resource<Handle>) -> wasmtime::Result<()> {
        self.table.delete(network)?;
        Ok(())
    }
}

type AddressStream = Resource<ip_name_lookup::ResolveAddressStream>;

impl ip_name_lookup::Host for NetworkView<'_> {
    fn resolve_addresses(
        &mut self,
        network: Resource<Handle>,
        name: String,
    ) -> SocketResult<AddressStream> {
        self.table.get(&network)?;
        let reach = Arc::clone(self.reach);
        let lookup = async move { Ok(reach.look_up(&name).await?.into_iter()) };
        let mut lookup = Lookup::Underway(Box::pin(lookup));
        // What is refused is refused at once.
        if let Poll::Ready(Err(fault)) = lookup.poll(&mut no_waiting()) {
            return Err(older(fault).into());
        }
        Ok(ours(&self.table.push(lookup)?))
    }
}

impl ip_name_lookup::HostResolveAddressStream for NetworkView<'_> {
    fn resolve_next_address(&mut self, stream: AddressStream) -> SocketResult<Option<IpAddress>> {
        let lookup = self.table.get_mut(&ours::<_, Lookup>(&stream))?;
        match lookup.poll(&mut no_waiting()) {
            Poll::Pending => Err(ErrorCode::WouldBlock.into()),
            Poll::Ready(Ok(addresses)) => Ok(addresses.next().map(Into::into)),
            Poll::Ready(Err(fault)) => Err(older(fault).into()),
        }
    }

    fn subscribe(&mut self, stream: AddressStream) -> wasmtime::Result<Resource<DynPollable>> {
        subscribe(self.table, ours::<_, Lookup>(&stream))
    }

    fn drop(&mut self, stream: AddressStream) -> wasmtime::Result<()> {
        self.table.delete(ours::<_, Lookup>(&stream))?;
        Ok(())
    }
}
