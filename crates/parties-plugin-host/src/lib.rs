//! Runs the parts of plugins (docs/architecture/21-plugins.md), and is the only
//! crate that knows wasmtime.
//!
//! The feature `server` is for the server parts (section 4 there):
//!
//! - [`PluginHost`] is what all of them have together: the engine, the thread
//!   that compiles, and what the machine gives them;
//! - [`Run`] is one plugin that runs: it is told what happens, and says how it
//!   ended;
//! - [`World`] is what a plugin can ask of the server and do in the party. The
//!   caller implements it;
//! - [`Restarts`] says when one that failed is started again;
//! - [`Log`] keeps what it wrote, and [`Meter`] says what it takes;
//! - [`Deeds`] counts what it writes into the chat and what it starts.
//!
//! A plugin is the code of a stranger. Whatever it does, it does not reach
//! outside of its folder and to no address its manifest does not name, it holds
//! up nobody but itself, and what it takes of the memory, the disk, the network
//! and the processor has a bound in [`limits`].
//! What compiling it takes is only sieved before (section 4.4 there).
//!
//! The feature `client` is for the parts behind a page (section 5), in
//! [`client`].
//!
//! `voice` is not there yet and refuses. The server gets the sound of `audio`
//! as samples.
#![cfg(any(feature = "server", feature = "client"))]

mod bindings;
mod bucket;
#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "server")]
mod commands;
mod compiler;
#[cfg(feature = "server")]
mod deeds;
mod engine;
#[cfg(feature = "server")]
mod events;
#[cfg(feature = "server")]
mod files;
#[cfg(feature = "server")]
mod held;
#[cfg(feature = "server")]
mod host;
#[cfg(feature = "server")]
mod interfaces;
pub mod limits;
#[cfg(feature = "server")]
mod log;
mod memory;
mod meter;
#[cfg(feature = "server")]
mod network;
#[cfg(feature = "server")]
mod open;
#[cfg(feature = "server")]
mod output;
#[cfg(feature = "server")]
mod pause;
#[cfg(feature = "server")]
mod plugin;
mod pool;
mod processor;
#[cfg(feature = "server")]
mod queues;
#[cfg(feature = "server")]
mod restarts;
#[cfg(feature = "server")]
mod run;
#[cfg(feature = "server")]
mod sounds;
#[cfg(feature = "server")]
mod stage;
mod texts;
#[cfg(feature = "server")]
mod usage;
mod words;
#[cfg(feature = "server")]
pub mod world;

pub use compiler::CompileError;
pub use engine::HostError;

#[cfg(feature = "server")]
pub use {
    deeds::Deeds,
    files::{Disk, SystemDisk, folder_size},
    host::{Code, HostOptions, PluginHost},
    log::{Log, LogLine, LogSource},
    network::{Block, Networks, Outside, Resolver, SystemNetworks, SystemResolver},
    queues::{Busy, Credit, PageError},
    restarts::Restarts,
    run::{End, Failure, Line, Patience, Run, Start, StartError},
    usage::{Meter, Usage},
    world::World,
};
