//! What all plugins of a server have together: the engine, the compiler and
//! the shares of the machine.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use parties_plugin_api::check_cost;
use tokio::sync::Semaphore;
use wasmtime::Engine;
use wasmtime::component::Linker;

use crate::bindings::server::ServerPartPre;
use crate::compiler::{self, CompileError, Compiler, Turns};
use crate::engine::{self, HostError, Tasks};
use crate::files::{AllFiles, Part};
use crate::limits::{
    DEFAULT_ALL_DISK_MB, DEFAULT_ALL_IN_MBIT, DEFAULT_ALL_MEMORY_MB, DEFAULT_ALL_OPEN_FILES,
    DEFAULT_ALL_OUT_MBIT, MAX_ALL_LOOKUPS,
};
use crate::meter::Machine;
use crate::network::{AllNetwork, AllTraffic, Tls};
use crate::open::{AllOpen, Places};
use crate::plugin::{Plugin, add_to_linker};
use crate::pool::{Pool, Reservation};
use crate::processor::half_of_the_machine;
use crate::words;

const MIB: u64 = 1024 * 1024;

/// What the host of the server decides (docs/architecture/21-plugins.md,
/// section 8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostOptions {
    /// The memory of all plugins together, in MiB.
    pub memory_mb: u32,
    /// The files of all running plugins together, in MiB.
    pub disk_mb: u32,
    /// How many files, folders and connections all plugins together have open.
    /// The server must be allowed them beside its own, and for each plugin the
    /// few more that a single call of it opens on its way.
    pub open_files: u32,
    /// The share of all plugins together, in percent of one core. 0 is half
    /// of the machine.
    pub processor_percent: u32,
    /// What all plugins together receive, in Mbit/s.
    pub in_mbit: u32,
    /// What they send.
    pub out_mbit: u32,
    /// Single addresses they may reach though these are not on the internet,
    /// over TCP and UDP alike, as far as their manifests ask for it.
    pub allow_addresses: Vec<SocketAddr>,
    /// The ports they may listen on.
    pub listen_ports: Vec<u16>,
    /// Authorities they believe beside those of the system, each a
    /// certificate as DER.
    pub authorities: Vec<Vec<u8>>,
}

impl Default for HostOptions {
    fn default() -> Self {
        Self {
            memory_mb: DEFAULT_ALL_MEMORY_MB,
            disk_mb: DEFAULT_ALL_DISK_MB,
            open_files: DEFAULT_ALL_OPEN_FILES,
            processor_percent: 0,
            in_mbit: DEFAULT_ALL_IN_MBIT,
            out_mbit: DEFAULT_ALL_OUT_MBIT,
            allow_addresses: Vec::new(),
            listen_ports: Vec::new(),
            authorities: Vec::new(),
        }
    }
}

impl HostOptions {
    fn processor_share(&self) -> u32 {
        match self.processor_percent {
            0 => half_of_the_machine(),
            percent => percent,
        }
    }
}

/// A server part, ready to run.
#[derive(Clone)]
pub struct Code {
    pub(crate) part: ServerPartPre<Plugin>,
}

impl std::fmt::Debug for Code {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Code").finish_non_exhaustive()
    }
}

/// Runs plugins. When it is dropped nothing new can be compiled; plugins that
/// run go on.
pub struct PluginHost {
    pub(crate) engine: Engine,
    pub(crate) machine: Machine,
    memory: Arc<Pool>,
    disk: Arc<AllFiles>,
    open: Arc<AllOpen>,
    pub(crate) network: AllNetwork,
    compiler: Compiler<Code, CompileError>,
}

fn network(options: &HostOptions) -> AllNetwork {
    let traffic = AllTraffic::new(options.in_mbit, options.out_mbit, Instant::now());
    // 0 is no port but the wish for any.
    let ports = options.listen_ports.iter().copied();
    AllNetwork {
        allowed: options.allow_addresses.as_slice().into(),
        listen_ports: ports.filter(|port| *port != 0).collect(),
        traffic: Arc::new(traffic),
        lookups: Arc::new(Semaphore::new(MAX_ALL_LOOKUPS)),
        tls: Tls::new(options.authorities.clone()),
    }
}

impl PluginHost {
    /// Starts the engine, its clock and the thread that compiles.
    ///
    /// # Errors
    ///
    /// When this machine runs no machine code of a plugin, or not as it is
    /// asked for.
    pub fn new(options: &HostOptions) -> Result<Self, HostError> {
        let runtime = engine::start(Tasks::Allowed)?;
        let mut linker = Linker::new(&runtime);
        add_to_linker(&mut linker).map_err(|error| HostError::Engine(words::of(&error)))?;
        let machine = Machine::start(runtime.clone(), options.processor_share())?;
        let open_files = usize::try_from(options.open_files).unwrap_or(usize::MAX);
        let compile = move |code: &[u8]| compile(&linker, code);
        let compiler = Compiler::start(compile, machine.processor(), Turns::default())?;
        Ok(Self {
            engine: runtime,
            machine,
            memory: Arc::new(Pool::new(u64::from(options.memory_mb) * MIB)),
            disk: Arc::new(AllFiles::new(u64::from(options.disk_mb) * MIB)),
            open: Arc::new(AllOpen::new(open_files)),
            network: network(options),
            compiler,
        })
    }

    /// Compiles the `server.wasm` of a checked package. One is compiled at a
    /// time; whoever asks waits for those before.
    ///
    /// # Errors
    ///
    /// When it is no server part, or needs what is not there.
    pub async fn compile(&self, code: Vec<u8>) -> Result<Code, CompileError> {
        self.compiler.begin(code).await?.result().await
    }

    /// What nobody has taken of the memory of all plugins.
    pub(crate) fn free_memory(&self) -> u64 {
        self.memory.free()
    }

    pub(crate) fn reserve_memory(&self, bytes: u64) -> Option<Reservation> {
        self.memory.reserve(bytes)
    }

    /// The place of a plugin in the disk space of all of them.
    pub(crate) fn disk_place(&self) -> Part {
        self.disk.part()
    }

    /// The places of a plugin for what it has open, if any are left. It may
    /// have so many connections.
    pub(crate) fn open_places(&self, connections: usize) -> Option<Places> {
        self.open.places(connections)
    }
}

/// Makes a server part of a component.
fn compile(linker: &Linker<Plugin>, code: &[u8]) -> Result<Code, CompileError> {
    let broken = |error: wasmtime::Error| CompileError::Code(words::of(&error));
    let missing = |error: wasmtime::Error| CompileError::Missing(words::of(&error));
    check_cost(code).map_err(|error| CompileError::Code(error.to_string()))?;
    let component = compiler::component(linker.engine(), code)?;
    let ready = linker.instantiate_pre(&component).map_err(missing)?;
    let part = ServerPartPre::new(ready).map_err(broken)?;
    Ok(Code { part })
}
