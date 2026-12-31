//! The plugin that tries to get out of the sandbox of the server.

#[path = "building.rs"]
pub mod building;
#[path = "program.rs"]
pub mod program;

use std::sync::OnceLock;

/// The component `plugins/escape`.
pub fn escape() -> &'static [u8] {
    static BUILT: OnceLock<Vec<u8>> = OnceLock::new();
    BUILT.get_or_init(|| building::build("escape", "wasm32-wasip2"))
}
