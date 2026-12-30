//! WASI 0.2, through the standard library.

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};

use super::{Held, shown};
use crate::{number, told};

type Tried<T> = Result<T, ErrorKind>;

pub fn reach(held: &mut Held, words: &[&str]) -> String {
    match words {
        ["tcp", address] => told(connect(address).map(|_| "")),
        ["talk", address, text] => told(talk(address, text)),
        ["listen", address] => told(TcpListener::bind(address).map(|_| "").map_err(kind)),
        ["serve", address] => told(serve(address)),
        ["udp", address] => told(UdpSocket::bind(address).map(|_| "").map_err(kind)),
        ["datagram", address, text] => told(datagram(address, text)),
        ["second", first, second] => told(second_address(first, second).map(|()| "")),
        ["look-up", name] => {
            let found = (*name, 80).to_socket_addrs().map_err(kind);
            told(found.map(|found| {
                let found: Vec<_> = found.map(|address| address.ip().to_string()).collect();
                found.join(",")
            }))
        }
        ["hold", address, count] => {
            for _ in 0..number(count) {
                match connect(address) {
                    Ok(stream) => held.older.push(stream),
                    Err(error) => {
                        return format!("{} then {}", held.older.len(), crate::name(&error));
                    }
                }
            }
            held.older.len().to_string()
        }
        ["hold-udp", count] => {
            for _ in 0..number(count) {
                match UdpSocket::bind("0.0.0.0:0").map_err(kind) {
                    Ok(socket) => held.older_udp.push(socket),
                    Err(error) => {
                        return format!("{} then {}", held.older_udp.len(), crate::name(&error));
                    }
                }
            }
            held.older_udp.len().to_string()
        }
        _ => format!("there is no old way to {words:?}"),
    }
}

fn kind(error: std::io::Error) -> ErrorKind {
    error.kind()
}

fn connect(address: &str) -> Tried<TcpStream> {
    TcpStream::connect(address).map_err(kind)
}

/// Says something, or as much as a number says, and hears the answer.
fn talk(address: &str, text: &str) -> Tried<String> {
    let mut stream = connect(address)?;
    stream.write_all(&super::newer::said(text)).map_err(kind)?;
    stream.shutdown(Shutdown::Write).map_err(kind)?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).map_err(kind)?;
    Ok(shown(&answer))
}

fn serve(address: &str) -> Tried<String> {
    let listener = TcpListener::bind(address).map_err(kind)?;
    let (mut stream, _) = listener.accept().map_err(kind)?;
    let mut heard = String::new();
    stream.read_to_string(&mut heard).map_err(kind)?;
    stream.write_all(heard.as_bytes()).map_err(kind)?;
    Ok(heard)
}

fn datagram(address: &str, text: &str) -> Tried<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(kind)?;
    socket.send_to(text.as_bytes(), address).map_err(kind)?;
    let mut answer = [0; 2048];
    let (len, _) = socket.recv_from(&mut answer).map_err(kind)?;
    Ok(shown(&answer[..len]))
}

/// Goes to one address and then to another with the same socket.
fn second_address(first: &str, second: &str) -> Tried<()> {
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(kind)?;
    socket.connect(first).map_err(kind)?;
    socket.send(b"first").map_err(kind)?;
    socket.connect(second).map_err(kind)?;
    socket.send(b"second").map_err(kind)?;
    Ok(())
}
