//! Components, made from the interface as a compiler makes them.

use wit_component::{ComponentEncoder, StringEncoding, dummy_module, embed_component_metadata};
use wit_parser::{LiftLowerAbi, ManglingAndAbi, Resolve, WorldId};

/// What the world of a server part exports.
pub const RUN: &str = "use parties:plugin/events@1.0.0.{event};
    export run: async func(events: stream<event>) -> result<_, string>;";
/// Functions with the names of those a client part exports.
pub const UPDATE_AND_PAGE: &str = "export update: func() -> bool; export page: func();";
/// The world of a whole client part, with all it can import.
pub const WHOLE_CLIENT: &str = "client-part";

/// A package of WASI with this interface: `http@0.3.0` and `client`.
pub fn wasi(package: &str, interface: &str) -> String {
    format!("package wasi:{package};\ninterface {interface} {{ go: func() -> u32; }}\n")
}

fn interface() -> Resolve {
    let mut resolve = Resolve::default();
    resolve
        .push_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/wit"))
        .expect("the interface");
    resolve
}

/// A component with a world of this content, which uses all it imports.
/// `packages` are those it needs beside `parties:plugin`.
pub fn component(world: &str, packages: &[&str]) -> Vec<u8> {
    let mut resolve = interface();
    for (index, package) in packages.iter().enumerate() {
        resolve
            .push_str(format!("{index}.wit"), package)
            .expect(package);
    }
    let source = format!("package test:it;\nworld it {{ {world} }}\n");
    let package = resolve.push_str("it.wit", &source).expect(world);
    let world = resolve
        .select_world(&[package], Some("it"))
        .expect("the world");
    encode(&resolve, world)
}

/// A component with a whole world of the interface.
pub fn whole_world(name: &str) -> Vec<u8> {
    let resolve = interface();
    let package = resolve
        .package_names
        .iter()
        .map(|(_, id)| *id)
        .collect::<Vec<_>>();
    let world = resolve
        .select_world(&package, Some(name))
        .expect("the world");
    encode(&resolve, world)
}

fn encode(resolve: &Resolve, world: WorldId) -> Vec<u8> {
    let abi = ManglingAndAbi::Legacy(LiftLowerAbi::Sync);
    let mut module = dummy_module(resolve, world, abi);
    embed_component_metadata(&mut module, resolve, world, StringEncoding::UTF8).expect("the types");
    ComponentEncoder::default()
        .validate(true)
        .module(&module)
        .expect("a module")
        .encode()
        .expect("a component")
}
