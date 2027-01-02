//! The client parts of plugins (docs/architecture/21-plugins.md, section 5):
//! an instance for each open page, and no page that breaks a rule.
//!
//! - [`PageHost`] is what all pages of a program have together, and compiles;
//! - [`PageCode`] is a compiled client part, which its pages share;
//! - [`OpenPage`] is one page: it is told what happens, and gives what changed
//!   on it;
//! - [`Sending`] counts what all pages of one party send, and [`Sounding`] the
//!   sounds of one page.
//!
//! Nothing here knows a window or a connection. What a page looks like is in
//! [`parties_plugin_api::page`].

mod calls;
mod desk;
mod given;
mod imports;
mod life;
mod open;

use std::pin::pin;
use std::sync::{Arc, LazyLock};

use parties_plugin_api::limits::MAX_CODE_LEN;
use parties_plugin_api::{ApiVersion, ComponentError, check_client};
use tokio::sync::watch;
use tokio::time::timeout;
use wasmtime::component::Linker;

use self::calls::Calls;
use crate::bindings::client::ClientPartPre;
use crate::compiler::{self, CompileError, Compiler, Compiling, Turns};
use crate::engine::{self, HostError, Tasks};
use crate::limits::{
    COMPILER_TURN_SOON, COMPILING_CLIENT, MAX_CLIENTS_COMPILED_LEN, MAX_HOST_PAGES,
};
use crate::meter::Machine;
use crate::pool::{Pool, Reservation};
use crate::processor::half_of_the_machine;
use crate::words;

pub use self::calls::{PartyTime, Sending, Sounding};
pub use self::desk::{Context, Member, News};
pub use self::open::{Hand, Next, OpenError, OpenPage, PageEnd, PageStart, PageUsage};

/// One client part is compiled at a time in the whole process, however many
/// hosts there are.
static COMPILING: LazyLock<Turns> = LazyLock::new(Turns::default);

/// Why a client part cannot be loaded.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LoadError {
    /// It is too large to be looked at.
    #[error("the code of the page has more than {MAX_CODE_LEN} bytes")]
    TooLarge,
    /// It was refused before it was compiled.
    #[error("the code of the page is refused: {0}")]
    Refused(#[from] ComponentError),
    /// It cannot be compiled.
    #[error(transparent)]
    Compile(#[from] CompileError),
    /// The compiler still works on it. What comes of that is thrown away.
    #[error("the code of the page takes too long to compile")]
    TooSlow,
    /// The compiler works on something else for too long.
    #[error("another plugin takes too long to compile")]
    Busy,
    /// The others take all the room there is.
    #[error("the pages that are open take all the room there is for their code")]
    NoRoom,
}

/// A client part, ready to run.
#[derive(Clone)]
pub struct PageCode {
    part: ClientPartPre<Calls>,
    /// Its place among the compiled code of all of them.
    _room: Arc<Reservation>,
}

impl std::fmt::Debug for PageCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("PageCode").finish_non_exhaustive()
    }
}

/// What the pages of a host have together of the machine it runs on.
///
/// The values of a client are the [default](Self::default). A server that runs
/// pages beside its plugins gives them a part of what it has for both
/// (docs/architecture/21-plugins.md, sections 4.3 and 13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageHostOptions {
    /// What all pages and the compiler have of the processor, in percent of one
    /// core.
    pub processor_percent: u32,
    /// The most pages that are open at a time.
    pub pages: usize,
}

impl Default for PageHostOptions {
    /// Half of the cores, and 16 pages.
    fn default() -> Self {
        Self {
            processor_percent: half_of_the_machine(),
            pages: MAX_HOST_PAGES,
        }
    }
}

/// Runs the client parts of plugins. When it is dropped nothing new can be
/// loaded; pages that are open go on.
pub struct PageHost {
    engine: wasmtime::Engine,
    machine: Machine,
    /// Places for open pages.
    pages: Arc<Pool>,
    compiler: Compiler<PageCode, LoadError>,
}

impl PageHost {
    /// Starts the engine, its clock and the thread that compiles.
    ///
    /// # Errors
    ///
    /// When this machine runs no machine code of a plugin.
    pub fn new(options: PageHostOptions) -> Result<Self, HostError> {
        let runtime = engine::start(Tasks::None)?;
        let mut linker = Linker::new(&runtime);
        imports::add_to_linker(&mut linker)
            .map_err(|error| HostError::Engine(words::of(&error)))?;
        let machine = Machine::start(runtime.clone(), options.processor_percent)?;
        let room = Arc::new(Pool::new(MAX_CLIENTS_COMPILED_LEN as u64));
        let compile = move |code: &[u8]| compile(&linker, &room, code);
        let compiler = Compiler::start(compile, machine.processor(), Arc::clone(&COMPILING))?;
        Ok(Self {
            engine: runtime,
            machine,
            pages: Arc::new(Pool::new(options.pages as u64)),
            compiler,
        })
    }

    /// Compiles a `client.wasm`. One of them is compiled at a time in the whole
    /// program; whoever asks waits for those before, but not for
    /// longer than 20 seconds, nor for longer than that for its own. It is
    /// called within a tokio runtime with timers.
    ///
    /// The code is let go of when the compiler is done with it. That is before
    /// this answers, but not when this gives up or is not waited for: whatever
    /// holds the code can so say how long the compiler works on it.
    ///
    /// # Errors
    ///
    /// A [`LoadError`]: it is no client part, asks for something it is not
    /// given, or takes too much.
    pub async fn load(
        &self,
        code: impl AsRef<[u8]> + Send + 'static,
    ) -> Result<PageCode, LoadError> {
        self.load_telling(code, &watch::Sender::new(false)).await
    }

    /// The same, and `waits` says while it lasts whether the compiler works on
    /// something else first.
    ///
    /// # Errors
    ///
    /// As of [`load`](Self::load).
    pub async fn load_telling(
        &self,
        code: impl AsRef<[u8]> + Send + 'static,
        waits: &watch::Sender<bool>,
    ) -> Result<PageCode, LoadError> {
        if code.as_ref().len() > MAX_CODE_LEN {
            return Err(LoadError::TooLarge);
        }
        in_time(&self.compiler, code, waits).await
    }
}

/// Waits for the compiler, for its turn and for its work each only so long.
async fn in_time<T: Send + 'static>(
    compiler: &Compiler<T, LoadError>,
    code: impl AsRef<[u8]> + Send + 'static,
    waits: &watch::Sender<bool>,
) -> Result<T, LoadError> {
    let compiling = timeout(COMPILING_CLIENT, turn(compiler, code, waits)).await;
    let compiling = compiling.map_err(|_| LoadError::Busy)??;
    let compiled = timeout(COMPILING_CLIENT, compiling.result()).await;
    compiled.map_err(|_| LoadError::TooSlow)?
}

/// Waits for the turn of this code, and says so when that is not at once.
async fn turn<T: Send + 'static>(
    compiler: &Compiler<T, LoadError>,
    code: impl AsRef<[u8]> + Send + 'static,
    waits: &watch::Sender<bool>,
) -> Result<Compiling<T, LoadError>, LoadError> {
    let mut begins = pin!(compiler.begin(code));
    if let Ok(begun) = timeout(COMPILER_TURN_SOON, &mut begins).await {
        return begun;
    }
    waits.send_replace(true);
    let begun = begins.await;
    waits.send_replace(false);
    begun
}

fn compile(linker: &Linker<Calls>, room: &Arc<Pool>, code: &[u8]) -> Result<PageCode, LoadError> {
    let broken = |error: wasmtime::Error| CompileError::Code(words::of(&error));
    // It names whatever is not ours, and the compiler sees nothing of it.
    check_client(code, ApiVersion::CURRENT)?;
    let component = compiler::component(linker.engine(), code)?;
    let len = u64::try_from(compiler::compiled_len(&component)).unwrap_or(u64::MAX);
    let room = room.reserve(len).ok_or(LoadError::NoRoom)?;
    let ready = linker.instantiate_pre(&component).map_err(broken)?;
    let part = ClientPartPre::new(ready).map_err(broken)?;
    Ok(PageCode {
        part,
        _room: Arc::new(room),
    })
}

#[cfg(test)]
mod tests;
