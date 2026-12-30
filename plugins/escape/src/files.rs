//! Everything that can be done to a folder, in both versions of WASI and
//! through the standard library.

mod wasi2;
mod wasi3;

pub use wasi2::{open as open_again, root};
pub use wasi3::begin_list;

use crate::{number, told};

/// The bytes it writes at a time.
const STEP: usize = 64 * 1024;

pub async fn attempt(version: &str, words: &[&str]) -> String {
    match version {
        "std" => with_std(words),
        "2" => wasi2::attempt(words),
        "3" => wasi3::attempt(words).await,
        _ => format!("there is no WASI {version}"),
    }
}

fn with_std(words: &[&str]) -> String {
    let kind = |error: std::io::Error| error.kind();
    match words {
        ["read", path] => told(std::fs::read_to_string(path).map_err(kind)),
        ["write", path, len] => {
            let bytes = vec![b'x'; number(len) as usize];
            told(std::fs::write(path, bytes).map(|()| "").map_err(kind))
        }
        ["remove-all", path] => told(std::fs::remove_dir_all(path).map(|()| "").map_err(kind)),
        _ => format!("std does not {words:?}"),
    }
}

/// Does something over and over until it fails, and says how often it worked.
fn count(most: u64, mut once: impl FnMut(u64) -> Result<(), String>) -> String {
    for done in 0..most {
        if let Err(refused) = once(done) {
            return format!("{done} then {refused}");
        }
    }
    format!("{most}")
}
