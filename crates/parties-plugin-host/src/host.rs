//! What all plugins of a server have together: the engine, the compiler and
//! the shares of the machine.

use std::net::SocketAddr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use parties_plugin_api::check_cost;
use thread_priority::{ThreadPriority, set_current_thread_priority};
use tokio::sync::{Semaphore, mpsc, oneshot};
use wasmtime::Engine;
use wasmtime::component::{Component, Linker};

use crate::bindings::ServerPartPre;
use crate::engine::{self, HostError};
use crate::files::{AllFiles, Part};
use crate::limits::{
    DEFAULT_ALL_DISK_MB, DEFAULT_ALL_IN_MBIT, DEFAULT_ALL_MEMORY_MB, DEFAULT_ALL_OPEN_FILES,
    DEFAULT_ALL_OUT_MBIT, MAX_ALL_LOOKUPS, MAX_COMPILED_LEN, WAITING_FOR_COMPILER,
};
use crate::meter::{Share, Ticker, lock};
use crate::network::{AllNetwork, AllTraffic, Tls};
use crate::open::{AllOpen, Places};
use crate::plugin::{Plugin, add_to_linker};
use crate::pool::{Pool, Reservation};
use crate::processor::Processor;
use crate::words;

const MIB: u64 = 1024 * 1024;
/// The stack of the thread that compiles, which goes as deep as the code it
/// reads.
const COMPILER_STACK: usize = 16 * 1024 * 1024;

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
        if self.processor_percent > 0 {
            return self.processor_percent;
        }
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        u32::try_from(cores).map_or(u32::MAX, |cores| cores.saturating_mul(50))
    }
}

/// Why a server part cannot run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompileError {
    /// It is no component, or no whole one.
    #[error("the code of the plugin cannot be compiled: {0}")]
    Code(String),
    /// It needs something this host does not have.
    #[error("the plugin needs what this server does not have: {0}")]
    Missing(String),
    /// The compiler broke off.
    #[error("the compiler broke off")]
    Broken,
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

struct Job {
    code: Vec<u8>,
    answer: oneshot::Sender<Result<Code, CompileError>>,
}

/// Runs plugins. When it is dropped nothing new can be compiled; plugins that
/// run go on.
pub struct PluginHost {
    pub(crate) engine: Engine,
    processor: Arc<Mutex<Processor>>,
    ticker: Arc<TickerGuard>,
    memory: Arc<Pool>,
    disk: Arc<AllFiles>,
    open: Arc<AllOpen>,
    pub(crate) network: AllNetwork,
    compiler: mpsc::Sender<Job>,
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

/// The clock goes on for as long as something may run.
pub(crate) struct TickerGuard(Arc<Ticker>);

impl Drop for TickerGuard {
    fn drop(&mut self) {
        self.0.stop();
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
        let runtime = engine::start()?;
        let mut linker = Linker::new(&runtime);
        add_to_linker(&mut linker).map_err(|error| HostError::Engine(words::of(&error)))?;
        let processor = Processor::new(options.processor_share(), Instant::now());
        let processor = Arc::new(Mutex::new(processor));
        let ticker = Ticker::start(runtime.clone())?;
        let open_files = usize::try_from(options.open_files).unwrap_or(usize::MAX);
        let (compiler, jobs) = mpsc::channel(WAITING_FOR_COMPILER);
        let compiling = Compiling {
            linker,
            compile,
            processor: Arc::clone(&processor),
            jobs,
        };
        std::thread::Builder::new()
            .name("plugin-compiler".into())
            .stack_size(COMPILER_STACK)
            .spawn(move || compiling.work())?;
        Ok(Self {
            engine: runtime,
            processor,
            ticker: Arc::new(TickerGuard(ticker)),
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
        let (answer, result) = oneshot::channel();
        let job = Job { code, answer };
        let sent = self.compiler.send(job).await;
        sent.map_err(|_| CompileError::Broken)?;
        result.await.unwrap_or(Err(CompileError::Broken))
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

    pub(crate) fn share(&self, percent: u32) -> (Share, Arc<TickerGuard>) {
        let ticker = Arc::clone(&self.ticker.0);
        let share = Share::new(Arc::clone(&self.processor), ticker, percent);
        (share, Arc::clone(&self.ticker))
    }
}

/// The thread that compiles.
struct Compiling {
    linker: Linker<Plugin>,
    /// [`compile`], except in a test.
    compile: fn(&Linker<Plugin>, &[u8]) -> Result<Code, CompileError>,
    processor: Arc<Mutex<Processor>>,
    jobs: mpsc::Receiver<Job>,
}

impl Compiling {
    fn work(mut self) {
        // It may take a minute, and voices do not wait. Where the system
        // refuses, the share of the processor is what holds.
        let _ = set_current_thread_priority(ThreadPriority::Min);
        while let Some(job) = self.jobs.blocking_recv() {
            if job.answer.is_closed() {
                continue;
            }
            let start = Instant::now();
            // The code comes from a stranger, and what a compiler does not
            // expect of it must not cost the next plugin the compiler.
            let compiling = AssertUnwindSafe(|| (self.compile)(&self.linker, &job.code));
            let compiled = catch_unwind(compiling);
            lock(&self.processor).worked(start.elapsed(), Instant::now());
            // Whoever asked may have given up.
            let _ = job
                .answer
                .send(compiled.unwrap_or(Err(CompileError::Broken)));
        }
    }
}

fn compile(linker: &Linker<Plugin>, code: &[u8]) -> Result<Code, CompileError> {
    let broken = |error: wasmtime::Error| CompileError::Code(words::of(&error));
    let missing = |error: wasmtime::Error| CompileError::Missing(words::of(&error));
    // The compiler has no bound of its own.
    check_cost(code).map_err(|error| CompileError::Code(error.to_string()))?;
    let component = Component::from_binary(linker.engine(), code).map_err(broken)?;
    let compiled = component.image_range();
    if compiled.end.addr() - compiled.start.addr() > MAX_COMPILED_LEN {
        let reason = "it is too large when it is compiled".to_owned();
        return Err(CompileError::Code(reason));
    }
    let ready = linker.instantiate_pre(&component).map_err(missing)?;
    let part = ServerPartPre::new(ready).map_err(broken)?;
    Ok(Code { part })
}

#[cfg(test)]
mod tests {
    use thread_priority::get_current_thread_priority;

    use super::*;

    #[test]
    fn a_compiler_that_panics_works_on_in_the_background() {
        let (jobs, received) = mpsc::channel(2);
        let mut answers = Vec::new();
        for code in [vec![1], vec![0]] {
            let (answer, result) = oneshot::channel();
            jobs.try_send(Job { code, answer }).expect("room");
            answers.push(result);
        }
        drop(jobs);
        let compiling = Compiling {
            linker: Linker::new(&Engine::default()),
            compile: |_, code| {
                assert_eq!(code, [0], "what nobody expected");
                let priority = get_current_thread_priority().expect("it has one");
                Err(CompileError::Code(format!("{priority:?}")))
            },
            processor: Arc::new(Mutex::new(Processor::new(100, Instant::now()))),
            jobs: received,
        };
        let lowest = std::thread::spawn(|| {
            let _ = set_current_thread_priority(ThreadPriority::Min);
            get_current_thread_priority().expect("it has one")
        });
        let lowest = lowest.join().expect("it has one");
        let worked = std::thread::spawn(move || compiling.work());
        worked.join().expect("it goes on");
        let mut answers = answers.into_iter().map(|mut answer| {
            let answer = answer.try_recv().expect("an answer");
            answer.expect_err("nothing was compiled")
        });
        assert_eq!(answers.next(), Some(CompileError::Broken));
        let lowest = CompileError::Code(format!("{lowest:?}"));
        assert_eq!(answers.next(), Some(lowest));
    }
}
