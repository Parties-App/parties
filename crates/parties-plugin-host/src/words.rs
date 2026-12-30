//! Errors of the engine in words an owner can read.

use crate::limits::MAX_REASON_LEN;
use crate::log::shown;

/// The cause of an error, without the way it took through the code.
pub(crate) fn of(error: &wasmtime::Error) -> String {
    let mut words = Vec::new();
    for cause in error.chain().map(ToString::to_string) {
        if !cause.contains("wasm backtrace:") {
            words.push(cause);
        }
    }
    cut(&words.join(": "))
}

/// A reason of the plugin's own, on one line and no longer than ours.
pub(crate) fn cut(reason: &str) -> String {
    let line = reason.replace(['\r', '\n'], " ");
    let end = line.floor_char_boundary(MAX_REASON_LEN);
    shown(&line.as_bytes()[..end])
}
