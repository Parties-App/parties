//! The thread that compiles. Each host has one, and those with the same
//! [`Turns`] compile one component at a time.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use thread_priority::{ThreadPriority, set_current_thread_priority};
use tokio::sync::{mpsc, oneshot};
use wasmtime::Engine;
use wasmtime::component::Component;

use crate::limits::{MAX_COMPILED_LEN, WAITING_FOR_COMPILER};
use crate::meter::lock;
use crate::processor::Processor;
use crate::words;

/// The stack of the thread that compiles, which goes as deep as the code it
/// reads.
const COMPILER_STACK: usize = 16 * 1024 * 1024;

/// Held by whoever compiles.
pub(crate) type Turns = Arc<Mutex<()>>;

/// Why a part of a plugin cannot run.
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

struct Job<T, E> {
    code: Box<dyn AsRef<[u8]> + Send>,
    begins: oneshot::Sender<()>,
    answer: oneshot::Sender<Result<T, E>>,
}

/// Code the compiler works on.
pub(crate) struct Compiling<T, E>(oneshot::Receiver<Result<T, E>>);

impl<T, E: From<CompileError>> Compiling<T, E> {
    /// What came of it.
    pub(crate) async fn result(self) -> Result<T, E> {
        let result = self.0.await;
        result.unwrap_or_else(|_| Err(CompileError::Broken.into()))
    }
}

/// Makes a `T` of each component it is given. The thread ends with this, after
/// what it works on.
pub(crate) struct Compiler<T, E> {
    jobs: mpsc::Sender<Job<T, E>>,
}

impl<T: Send + 'static, E: From<CompileError> + Send + 'static> Compiler<T, E> {
    /// Starts the thread. What it takes is held against the plugins of
    /// `processor`.
    pub(crate) fn start(
        compile: impl Fn(&[u8]) -> Result<T, E> + Send + 'static,
        processor: Arc<Mutex<Processor>>,
        turns: Turns,
    ) -> std::io::Result<Self> {
        let (jobs, received) = mpsc::channel(WAITING_FOR_COMPILER);
        std::thread::Builder::new()
            .name("plugin-compiler".into())
            .stack_size(COMPILER_STACK)
            .spawn(move || work(compile, &processor, &turns, received))?;
        Ok(Self { jobs })
    }

    /// Hands over code. This answers when its turn has come and the compiler
    /// works on it.
    pub(crate) async fn begin(
        &self,
        code: impl AsRef<[u8]> + Send + 'static,
    ) -> Result<Compiling<T, E>, E> {
        let (begins, has_begun) = oneshot::channel();
        let (answer, result) = oneshot::channel();
        let job = Job {
            code: Box::new(code),
            begins,
            answer,
        };
        let sent = self.jobs.send(job).await;
        sent.map_err(|_| CompileError::Broken)?;
        has_begun.await.map_err(|_| CompileError::Broken)?;
        Ok(Compiling(result))
    }
}

fn work<T, E: From<CompileError>>(
    compile: impl Fn(&[u8]) -> Result<T, E>,
    processor: &Mutex<Processor>,
    turns: &Mutex<()>,
    mut jobs: mpsc::Receiver<Job<T, E>>,
) {
    // It may take a minute.
    behind_voices();
    while let Some(job) = jobs.blocking_recv() {
        let Job {
            code,
            begins,
            answer,
        } = job;
        let turn = lock(turns);
        if answer.is_closed() {
            continue;
        }
        let _ = begins.send(());
        let start = Instant::now();
        // The code comes from a stranger, and what a compiler does not
        // expect of it must not cost the next plugin the compiler.
        let compiled = catch_unwind(AssertUnwindSafe(|| compile((*code).as_ref())));
        lock(processor).worked(start.elapsed(), Instant::now());
        drop(turn);
        // Whoever hears of the end is to find nothing of the work.
        drop(code);
        // Whoever asked may have given up.
        let _ = answer.send(compiled.unwrap_or_else(|_| Err(CompileError::Broken.into())));
    }
}

/// Puts this thread behind those that carry voices, which do not wait. Where
/// the system refuses, the share of the processor is what holds.
pub(crate) fn behind_voices() {
    let _ = set_current_thread_priority(ThreadPriority::Min);
}

/// Compiles a component that was looked at before: the compiler has no bound
/// of its own.
pub(crate) fn component(engine: &Engine, code: &[u8]) -> Result<Component, CompileError> {
    let broken = |error: wasmtime::Error| CompileError::Code(words::of(&error));
    let component = Component::from_binary(engine, code).map_err(broken)?;
    if compiled_len(&component) > MAX_COMPILED_LEN {
        let reason = "it is too large when it is compiled".to_owned();
        return Err(CompileError::Code(reason));
    }
    Ok(component)
}

/// The bytes of a component after it was compiled.
pub(crate) fn compiled_len(component: &Component) -> usize {
    let compiled = component.image_range();
    compiled.end.addr() - compiled.start.addr()
}

#[cfg(test)]
mod tests {
    use thread_priority::get_current_thread_priority;

    use super::*;

    fn processor() -> Arc<Mutex<Processor>> {
        Arc::new(Mutex::new(Processor::new(100, Instant::now())))
    }

    type Work = Box<dyn Fn(&[u8]) -> Result<(), CompileError> + Send>;

    async fn compiled(compiler: &Compiler<(), CompileError>, code: u8) -> CompileError {
        let compiling = compiler.begin(vec![code]).await.expect("it begins");
        compiling.result().await.expect_err("nothing was compiled")
    }

    #[tokio::test]
    async fn a_compiler_that_panics_works_on_in_the_background() {
        let compile = |code: &[u8]| {
            assert_eq!(code, [0], "what nobody expected");
            let priority = get_current_thread_priority().expect("it has one");
            Err(CompileError::Code(format!("{priority:?}")))
        };
        let compiler = Compiler::start(compile, processor(), Turns::default()).expect("a thread");
        let lowest = std::thread::spawn(|| {
            let _ = set_current_thread_priority(ThreadPriority::Min);
            get_current_thread_priority().expect("it has one")
        });
        let lowest = lowest.join().expect("it has one");
        assert_eq!(compiled(&compiler, 1).await, CompileError::Broken);
        let lowest = CompileError::Code(format!("{lowest:?}"));
        assert_eq!(compiled(&compiler, 0).await, lowest);
    }

    #[tokio::test]
    async fn two_compilers_take_turns() {
        let (enter, entered) = std::sync::mpsc::channel();
        let (leave, left) = std::sync::mpsc::channel::<()>();
        let held = move |_: &[u8]| {
            enter.send(()).expect("somebody waits");
            left.recv().expect("somebody lets it go");
            Err(CompileError::Broken)
        };
        let turns = Turns::default();
        let start = Compiler::<(), CompileError>::start;
        let first = start(Box::new(held) as Work, processor(), Arc::clone(&turns));
        let first = first.expect("a thread");
        let at_once = |_: &[u8]| Err(CompileError::Broken);
        let second = start(Box::new(at_once) as Work, processor(), turns).expect("a thread");
        let first = first.begin(Vec::new()).await.expect("it begins");
        entered.recv().expect("it works");
        let mut second = Box::pin(second.begin(Vec::new()));
        // Were nothing to hold it, it would have begun by now as a rule. What
        // holds it is a lock, so that no length of time makes this fail.
        let soon = std::time::Duration::from_millis(50);
        let early = tokio::time::timeout(soon, &mut second).await;
        assert!(early.is_err(), "both compile");
        leave.send(()).expect("it waits");
        assert_eq!(first.result().await, Err(CompileError::Broken));
        let second = second.await.expect("its turn");
        assert_eq!(second.result().await, Err(CompileError::Broken));
    }
}
