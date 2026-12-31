//! The engine every plugin runs in, and whether this machine lets it.
//!
//! Plugins run as machine code and in no other way
//! (docs/architecture/12-decisions.md, D-56).

use wasmtime::{Config, Engine, Instance, Module, Store};

use crate::limits::{CODE_STACK, MAX_CALL_LEN, MAX_HANDLES, MAX_TASK_ENTRIES, TASK_STACK};
use crate::words;

const MIB: u64 = 1024 * 1024;

/// Why no plugin can run here.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    /// wasmtime does not work on this machine as it is asked to.
    #[error("the engine of the plugins does not start: {0}")]
    Engine(String),
    /// There is no compiler for this kind of processor.
    #[error(
        "plugins run as machine code, and there is no compiler for the processor of this machine"
    )]
    NoCompiler,
    /// The system forbids memory that can be executed, or the code in it does
    /// not run.
    #[error("plugins run as machine code, and this system does not let the program make any: {0}")]
    NoMachineCode(String),
    /// A thread of the host cannot be started.
    #[error("a thread of the plugin host does not start: {0}")]
    Thread(#[from] std::io::Error),
}

/// Whether a component may have tasks of its own, which wait for each other
/// and for streams.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tasks {
    /// As a server part does for its whole life.
    Allowed,
    /// Its functions answer when they are called. One that waited for something
    /// would hold up its page without taking any time.
    #[cfg_attr(not(feature = "client"), expect(dead_code, reason = "for clients"))]
    None,
}

/// Bounds what code of a stranger may take of a store beside its memory.
pub(crate) fn bound<T>(store: &mut Store<T>) {
    store.set_hostcall_fuel(MAX_CALL_LEN);
    store.set_max_component_handles(MAX_HANDLES);
    if let Some(tasks) = store.concurrent_resource_table() {
        tasks.set_max_capacity(MAX_TASK_ENTRIES);
    }
}

/// Starts the engine for the machine this runs on.
///
/// # Errors
///
/// When this machine runs no machine code of a plugin.
pub(crate) fn start(tasks: Tasks) -> Result<Engine, HostError> {
    start_with(&config(tasks))
}

fn start_with(config: &Config) -> Result<Engine, HostError> {
    let engine = |error: wasmtime::Error| HostError::Engine(words::of(&error));
    let engine = Engine::new(config).map_err(engine)?;
    // wasmtime falls back to an interpreter by itself where it has no compiler.
    if engine.is_pulley() {
        return Err(HostError::NoCompiler);
    }
    let error = |error: wasmtime::Error| HostError::NoMachineCode(words::of(&error));
    match try_out(&engine).map_err(error)? {
        ANSWER => Ok(engine),
        other => Err(HostError::NoMachineCode(format!("{ANSWER} became {other}"))),
    }
}

const ANSWER: i32 = 42;

/// A module with the function `f`, which gives [`ANSWER`].
const SMALLEST: &[u8] = &[
    0, b'a', b's', b'm', 1, 0, 0, 0, // the version
    1, 5, 1, 0x60, 0, 1, 0x7f, // a type: nothing to one i32
    3, 2, 1, 0, // a function of it
    7, 5, 1, 1, b'f', 0, 0, // its name outside
    10, 6, 1, 4, 0, 0x41, 42, 0x0b, // what it does
];

/// Compiles and runs the smallest thing there is, so that what a system forbids
/// shows when the host starts and not as a fault of the first plugin.
fn try_out(engine: &Engine) -> wasmtime::Result<i32> {
    let module = Module::from_binary(engine, SMALLEST)?;
    let mut store = Store::new(engine, ());
    store.set_epoch_deadline(1);
    let instance = Instance::new(&mut store, &module, &[])?;
    let function = instance.get_typed_func::<(), i32>(&mut store, "f")?;
    function.call(&mut store, ())
}

fn config(tasks: Tasks) -> Config {
    let mut config = Config::new();
    config
        .wasm_component_model(true)
        .wasm_component_model_async(tasks == Tasks::Allowed)
        .wasm_memory64(false)
        // What recognizes speech or decodes sound is many times slower without.
        .wasm_simd(true)
        .wasm_relaxed_simd(true)
        .epoch_interruption(true)
        .max_wasm_stack(CODE_STACK)
        .async_stack_size(TASK_STACK)
        // Address space and not memory. A plugin never outgrows it, so its
        // memory is never copied to a larger place.
        .memory_reservation(u64::from(parties_plugin_api::limits::MAX_MEMORY_MB) * MIB)
        .memory_reservation_for_growth(0);
    config
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "server")]
    const TASKS: Tasks = Tasks::Allowed;
    #[cfg(not(feature = "server"))]
    const TASKS: Tasks = Tasks::None;

    fn config() -> Config {
        super::config(TASKS)
    }

    #[test]
    fn this_machine_runs_machine_code() {
        assert!(!start(TASKS).expect("it starts").is_pulley());
    }

    #[test]
    fn who_has_no_compiler_is_told_so() {
        // What wasmtime takes by itself on such a machine.
        let mut config = config();
        let interpreter = if cfg!(target_endian = "little") {
            "pulley64"
        } else {
            "pulley64be"
        };
        config.target(interpreter).expect("it is known");
        let refused = start_with(&config).expect_err("nothing runs");
        assert!(matches!(refused, HostError::NoCompiler), "{refused}");
    }

    #[test]
    fn who_cannot_run_the_code_is_told_so() {
        // Code for another system is as useless as code nobody may execute.
        let mut config = config();
        let system = if cfg!(target_os = "linux") {
            "pc-windows-msvc"
        } else {
            "unknown-linux-gnu"
        };
        let other = format!("{}-{system}", std::env::consts::ARCH);
        config.target(&other).expect("it is known");
        let refused = start_with(&config).expect_err("nothing runs");
        assert!(matches!(refused, HostError::NoMachineCode(_)), "{refused}");
    }
}
