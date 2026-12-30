//! Why something of the network does not happen, in both versions of WASI.

use std::io;

use wasmtime_wasi::p2::bindings::sockets::network::ErrorCode as Code2;
use wasmtime_wasi::p3::bindings::sockets::ip_name_lookup::ErrorCode as Lookup3;
use wasmtime_wasi::p3::bindings::sockets::types::ErrorCode as Code3;

/// A refusal of ours, or an error of the system.
#[derive(Debug)]
pub(super) enum Fault {
    /// `network` does not name it, or it is not on the internet.
    Denied,
    /// Too much is open already.
    NoPlace,
    /// Too much of it waits already.
    NoMemory,
    InvalidArgument,
    InvalidState,
    NotSupported,
    DatagramTooLarge,
    /// The name has no address.
    Unresolvable,
    System(io::Error),
}

impl From<io::Error> for Fault {
    fn from(error: io::Error) -> Self {
        Self::System(error)
    }
}

pub(super) fn older(fault: &Fault) -> Code2 {
    match fault {
        Fault::Denied => Code2::AccessDenied,
        Fault::NoPlace => Code2::NewSocketLimit,
        Fault::NoMemory => Code2::OutOfMemory,
        Fault::InvalidArgument => Code2::InvalidArgument,
        Fault::InvalidState => Code2::InvalidState,
        Fault::NotSupported => Code2::NotSupported,
        Fault::DatagramTooLarge => Code2::DatagramTooLarge,
        Fault::Unresolvable => Code2::NameUnresolvable,
        Fault::System(error) => Code2::from(error),
    }
}

pub(super) fn newer(fault: &Fault) -> Code3 {
    match fault {
        Fault::Denied => Code3::AccessDenied,
        Fault::NoPlace => Code3::Other(Some("too many connections are open".to_owned())),
        Fault::NoMemory => Code3::OutOfMemory,
        Fault::InvalidArgument => Code3::InvalidArgument,
        Fault::InvalidState => Code3::InvalidState,
        Fault::NotSupported => Code3::NotSupported,
        Fault::DatagramTooLarge => Code3::DatagramTooLarge,
        // No socket is asked for a name.
        Fault::Unresolvable => Code3::Other(None),
        Fault::System(error) => Code3::from(error),
    }
}

pub(super) fn newer_lookup(fault: &Fault) -> Lookup3 {
    match fault {
        Fault::Denied => Lookup3::AccessDenied,
        Fault::InvalidArgument => Lookup3::InvalidArgument,
        Fault::NoPlace => Lookup3::TemporaryResolverFailure,
        _ => Lookup3::NameUnresolvable,
    }
}
