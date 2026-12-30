//! WASI 0.3.

use std::future::{Future, poll_fn};
use std::net::SocketAddr;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::Poll;

use super::posts::MILLISECOND;
use super::{Held, shown};
use crate::bindings::wasi::clocks::monotonic_clock::wait_for;
use crate::bindings::wasi::sockets::ip_name_lookup::resolve_addresses;
use crate::bindings::wasi::sockets::types::{
    ErrorCode, IpAddress, IpAddressFamily, IpSocketAddress, Ipv4SocketAddress, Ipv6SocketAddress,
    TcpSocket, UdpSocket,
};
use crate::bindings::wit_stream;
use crate::{name, number, told};

type Tried<T> = Result<T, ErrorCode>;

/// A datagram on its way.
pub type Sending = Pin<Box<dyn Future<Output = Tried<()>>>>;

pub async fn reach(held: &mut Held, words: &[&str]) -> String {
    match words {
        ["tcp", address] => told(connect(address).await.map(|_| "")),
        ["talk", address, text] => told(talk(address, text).await),
        ["break-off", address, time] => told(break_off(address, number(time)).await.map(|()| "")),
        ["listen", address] => told(listen(address).await.map(|()| "")),
        ["listen-anywhere"] => {
            let socket = TcpSocket::create(IpAddressFamily::Ipv4);
            told(socket.and_then(|socket| socket.listen()).map(|_| ""))
        }
        ["serve", address] => told(serve(address).await),
        ["udp", address] => told(bound(address).map(|_| "")),
        ["datagram", address, text] => told(datagram(address, text).await),
        ["second", first, second] => told(second_address(first, second).await.map(|()| "")),
        ["options"] => told(options().map(|()| "")),
        ["look-up", name] => {
            let found = resolve_addresses((*name).to_owned()).await;
            told(found.map(|found| {
                let found: Vec<_> = found.into_iter().map(written).collect();
                found.join(",")
            }))
        }
        // All at the same time, and nobody waits for the answer.
        ["look-up-many", name, count] => {
            let mut lookups: Vec<_> = (0..number(count))
                .map(|_| Box::pin(resolve_addresses((*name).to_owned())))
                .collect();
            let begun = std::future::poll_fn(|context| {
                let under_way = lookups.iter_mut().filter_map(|lookup| {
                    let polled = lookup.as_mut().poll(context);
                    polled.is_pending().then_some(())
                });
                std::task::Poll::Ready(under_way.count())
            });
            begun.await.to_string()
        }
        // So many sockets, and so many datagrams of each at the same time.
        ["datagrams", address, sockets, each, len] => {
            let shape = (number(sockets), number(each), number(len) as usize);
            told(datagrams(held, address, shape).await)
        }
        ["hold", address, count] => {
            for _ in 0..number(count) {
                match connect(address).await {
                    Ok(socket) => held.newer.push(socket),
                    Err(error) => return format!("{} then {}", held.newer.len(), name(&error)),
                }
            }
            held.newer.len().to_string()
        }
        ["hold-udp", count] => {
            for _ in 0..number(count) {
                match UdpSocket::create(IpAddressFamily::Ipv4) {
                    Ok(socket) => held.newer_udp.push(socket),
                    Err(error) => return format!("{} then {}", held.newer_udp.len(), name(&error)),
                }
            }
            held.newer_udp.len().to_string()
        }
        _ => format!("there is no new way to {words:?}"),
    }
}

/// A word, or as many bytes as a number says.
pub fn said(text: &str) -> Vec<u8> {
    match text.parse() {
        Ok(len) => vec![b'x'; len],
        Err(_) => text.as_bytes().to_vec(),
    }
}

fn written(address: IpAddress) -> String {
    match address {
        IpAddress::Ipv4((a, b, c, d)) => std::net::IpAddr::from([a, b, c, d]),
        IpAddress::Ipv6((a, b, c, d, e, f, g, h)) => {
            std::net::IpAddr::from([a, b, c, d, e, f, g, h])
        }
    }
    .to_string()
}

fn parsed(address: &str) -> (IpAddressFamily, IpSocketAddress) {
    let address: SocketAddr = address.parse().expect("an address");
    match address {
        SocketAddr::V4(address) => {
            let [a, b, c, d] = address.ip().octets();
            let given = Ipv4SocketAddress {
                port: address.port(),
                address: (a, b, c, d),
            };
            (IpAddressFamily::Ipv4, IpSocketAddress::Ipv4(given))
        }
        SocketAddr::V6(address) => {
            let [a, b, c, d, e, f, g, h] = address.ip().segments();
            let given = Ipv6SocketAddress {
                port: address.port(),
                flow_info: address.flowinfo(),
                address: (a, b, c, d, e, f, g, h),
                scope_id: address.scope_id(),
            };
            (IpAddressFamily::Ipv6, IpSocketAddress::Ipv6(given))
        }
    }
}

async fn connect(address: &str) -> Tried<TcpSocket> {
    let (family, address) = parsed(address);
    let socket = TcpSocket::create(family)?;
    socket.connect(address).await?;
    Ok(socket)
}

async fn talk(address: &str, text: &str) -> Tried<String> {
    let socket = connect(address).await?;
    converse(&socket, said(text)).await
}

/// Takes back after so many milliseconds what was not taken of a long text, and
/// ends in good order.
async fn break_off(address: &str, time: u64) -> Tried<()> {
    let socket = connect(address).await?;
    let (mut mouth, words) = wit_stream::new();
    let sent = socket.send(words);
    {
        let mut talk = pin!(mouth.write_all(vec![b'x'; 12_000_000]));
        let mut time = pin!(wait_for(time * MILLISECOND));
        poll_fn(|context| {
            let is_said = talk.as_mut().poll(context).is_ready();
            if is_said || time.as_mut().poll(context).is_ready() {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
    }
    drop(mouth);
    sent.await
}

async fn converse(socket: &TcpSocket, text: Vec<u8>) -> Tried<String> {
    let (mut mouth, words) = wit_stream::new();
    let sent = socket.send(words);
    mouth.write_all(text).await;
    drop(mouth);
    sent.await?;
    let (answer, end) = socket.receive();
    let answer = answer.collect().await;
    end.await?;
    Ok(shown(&answer))
}

fn bind(address: &str) -> Tried<TcpSocket> {
    let (family, address) = parsed(address);
    let socket = TcpSocket::create(family)?;
    socket.bind(address)?;
    Ok(socket)
}

async fn listen(address: &str) -> Tried<()> {
    bind(address)?.listen().map(drop)
}

async fn serve(address: &str) -> Tried<String> {
    let socket = bind(address)?;
    let mut visitors = socket.listen()?;
    let visitor = visitors.next().await.expect("somebody comes");
    let (heard, end) = visitor.receive();
    let heard = heard.collect().await;
    end.await?;
    let (mut mouth, words) = wit_stream::new();
    let sent = visitor.send(words);
    mouth.write_all(heard.clone()).await;
    drop(mouth);
    sent.await?;
    Ok(shown(&heard))
}

fn bound(address: &str) -> Tried<UdpSocket> {
    let (family, address) = parsed(address);
    let socket = UdpSocket::create(family)?;
    socket.bind(address)?;
    Ok(socket)
}

async fn datagram(address: &str, text: &str) -> Tried<String> {
    let (family, address) = parsed(address);
    let socket = UdpSocket::create(family)?;
    socket.send(text.as_bytes().to_vec(), Some(address)).await?;
    let (answer, _) = socket.receive().await?;
    Ok(shown(&answer))
}

/// Begins to send them all, and says how many wait and how many were refused.
async fn datagrams(
    held: &mut Held,
    address: &str,
    (sockets, each, len): (u64, u64, usize),
) -> Tried<String> {
    let (family, address) = parsed(address);
    for _ in 0..sockets {
        let socket = Rc::new(UdpSocket::create(family)?);
        for _ in 0..each {
            let socket = Rc::clone(&socket);
            let sending = async move { socket.send(vec![b'x'; len], Some(address)).await };
            held.datagrams.push(Box::pin(sending));
        }
    }
    let mut refused = Vec::new();
    let begun = std::future::poll_fn(|context| {
        held.datagrams
            .retain_mut(|sending| match sending.as_mut().poll(context) {
                Poll::Pending => true,
                Poll::Ready(Ok(())) => false,
                Poll::Ready(Err(error)) => {
                    refused.push(name(&error));
                    false
                }
            });
        Poll::Ready(())
    });
    begun.await;
    let why = refused.first().map_or("", String::as_str);
    let waiting = held.datagrams.len();
    Ok(format!("{waiting} wait {} refused {why}", refused.len()))
}

/// Goes to one address and then to another with the same socket.
async fn second_address(first: &str, second: &str) -> Tried<()> {
    let (family, first) = parsed(first);
    let socket = UdpSocket::create(family)?;
    socket.send(b"first".to_vec(), Some(first)).await?;
    socket
        .send(b"second".to_vec(), Some(parsed(second).1))
        .await
}

/// What the host does not let a plugin change.
fn options() -> Tried<()> {
    let socket = TcpSocket::create(IpAddressFamily::Ipv4)?;
    socket.set_keep_alive_enabled(true)?;
    socket.set_receive_buffer_size(1 << 40)
}
