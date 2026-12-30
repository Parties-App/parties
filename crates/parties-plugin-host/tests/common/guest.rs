//! Builds the plugin. A machine that cannot fails the tests: a sandbox nobody
//! tried to get out of is not a tested one.

#[path = "program.rs"]
pub mod program;

use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

const TARGET: &str = "wasm32-wasip2";
/// With all its dependencies, behind other tests that build it too.
const BUILDING: Duration = Duration::from_secs(10 * 60);

/// The component `plugins/escape`.
pub fn escape() -> &'static [u8] {
    static BUILT: OnceLock<Vec<u8>> = OnceLock::new();
    BUILT.get_or_init(build)
}

fn build() -> Vec<u8> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the folder of all crates");
    let manifest = crates.with_file_name("plugins").join("Cargo.toml");
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugins");
    let cargo = Path::new(env!("CARGO"));
    let mut build = Command::new(cargo);
    build
        // The compiler beside this cargo. The one `PATH` finds is chosen by the
        // folder it starts in, and for a crate of the registry that is outside
        // of the repository and its rust-toolchain.toml.
        .env("RUSTC", cargo.with_file_name("rustc"))
        .args(["build", "--release", "--locked", "--package", "escape"])
        .args(["--target", TARGET])
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("--target-dir")
        .arg(&target);
    let (status, said) = program::run(&mut build, BUILDING);
    assert!(
        status.success(),
        "plugins/escape does not build. It needs the target {TARGET} of rust-toolchain.toml.\n{said}"
    );
    let built = target.join(TARGET).join("release").join("escape.wasm");
    std::fs::read(&built).unwrap_or_else(|error| panic!("{}: {error}", built.display()))
}
