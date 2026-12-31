//! Runs the server parts of plugins (docs/architecture/21-plugins.md,
//! section 4), and is the only crate that knows wasmtime.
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
//! `voice` is not there yet and refuses. The server gets the sound of `audio`
//! as samples.
#![cfg(feature = "server")]

mod bindings;
mod bucket;
mod commands;
mod deeds;
mod engine;
mod events;
mod files;
mod held;
mod host;
mod interfaces;
pub mod limits;
mod log;
mod memory;
mod meter;
mod network;
mod open;
mod output;
mod pause;
mod plugin;
mod pool;
mod processor;
mod queues;
mod restarts;
mod run;
mod sounds;
mod stage;
mod texts;
mod usage;
mod words;
pub mod world;

pub use deeds::Deeds;
pub use engine::HostError;
pub use files::{Disk, SystemDisk};
pub use host::{Code, CompileError, HostOptions, PluginHost};
pub use log::{Log, LogLine, LogSource};
pub use network::{Block, Networks, Outside, Resolver, SystemNetworks, SystemResolver};
pub use queues::{Busy, Credit, PageError};
pub use restarts::Restarts;
pub use run::{End, Failure, Line, Patience, Run, Start, StartError};
pub use usage::{Meter, Usage};
pub use world::World;
