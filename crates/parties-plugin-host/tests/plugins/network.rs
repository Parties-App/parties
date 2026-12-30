//! There is no network yet, in no version of WASI. These tests change with
//! the next part, which lets some of it through.

use std::net::{TcpListener, UdpSocket};

use parties_plugin_host::CompileError;
use wit_component::{ComponentEncoder, StringEncoding, dummy_module, embed_component_metadata};
use wit_parser::{LiftLowerAbi, ManglingAndAbi, Resolve};

use crate::common::{Escape, host};

#[tokio::test]
async fn nothing_can_be_reached_and_nobody_can_come_in() {
    let mut escape = Escape::start().await;
    // Something that would answer, so that a refusal is ours.
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    listener.set_nonblocking(true).expect("it does not wait");
    let tcp = listener.local_addr().expect("its address").port();
    let socket = UdpSocket::bind("127.0.0.1:0").expect("a port");
    socket.set_nonblocking(true).expect("it does not wait");
    let udp = socket.local_addr().expect("its address").port();
    for what in [
        format!("net 2 tcp 127.0.0.1:{tcp}"),
        "net 2 tcp [::1]:80".to_owned(),
        "net 2 listen 127.0.0.1:0".to_owned(),
        "net 2 listen 0.0.0.0:0".to_owned(),
        "net 2 udp 127.0.0.1:0".to_owned(),
        "net 2 look-up localhost".to_owned(),
        format!("net 3 tcp {tcp}"),
        "net 3 listen 0".to_owned(),
        format!("net 3 udp {udp}"),
        "net 3 look-up localhost".to_owned(),
    ] {
        let answer = escape.ask(&what).await;
        assert!(answer.starts_with("refused "), "{what}: {answer}");
    }
    let nobody = std::io::ErrorKind::WouldBlock;
    assert_eq!(listener.accept().expect_err("nobody came").kind(), nobody);
    let came = socket.recv(&mut [0; 8]);
    assert_eq!(came.expect_err("nothing came").kind(), nobody);
}

/// A server part that imports this interface as well.
fn importing(package: &str, interface: &str) -> Vec<u8> {
    let mut resolve = Resolve::default();
    let wit = concat!(env!("CARGO_MANIFEST_DIR"), "/../parties-plugin-api/wit");
    resolve.push_dir(wit).expect("our interface");
    let source = format!("package {package};\ninterface {interface} {{ go: func() -> u32; }}\n");
    resolve.push_str("other.wit", &source).expect("the other");
    let (name, version) = package.split_once('@').expect("a version");
    let world = format!(
        "package test:it;
        world it {{
            import {name}/{interface}@{version};
            use parties:plugin/events@1.0.0.{{event}};
            export run: async func(events: stream<event>) -> result<_, string>;
        }}"
    );
    let package = resolve.push_str("it.wit", &world).expect("the world");
    let world = resolve.select_world(&[package], Some("it")).expect("it");
    let abi = ManglingAndAbi::Legacy(LiftLowerAbi::Sync);
    let mut module = dummy_module(&resolve, world, abi);
    embed_component_metadata(&mut module, &resolve, world, StringEncoding::UTF8).expect("types");
    let encoder = ComponentEncoder::default().module(&module);
    encoder.expect("a module").encode().expect("a component")
}

#[tokio::test]
async fn who_needs_http_or_something_unknown_does_not_start() {
    for (package, interface) in [
        ("wasi:http@0.3.0", "client"),
        ("wasi:http@0.2.6", "outgoing-handler"),
        ("somebody:else@1.0.0", "thing"),
    ] {
        let compiled = host().compile(importing(package, interface)).await;
        let Err(CompileError::Missing(what)) = compiled else {
            panic!("{package}: {compiled:?}");
        };
        let name = package.split('@').next().expect("a name");
        assert!(what.contains(name), "{what}");
    }
}

#[tokio::test]
async fn what_is_no_component_does_not_compile() {
    for code in [
        &b""[..],
        b"\0asm\x01\0\0\0",
        b"\0asm\x0d\0\x01\0",
        b"no code",
    ] {
        let compiled = host().compile(code.to_vec()).await;
        assert!(compiled.is_err(), "{code:?}");
    }
}
