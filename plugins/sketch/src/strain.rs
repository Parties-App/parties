//! What a page must not do.

use std::hint::black_box;

use crate::bindings::parties::plugin::time;

/// Does this, if it is among what it knows.
pub fn obey(text: &str) {
    let (what, how) = text.split_once(' ').unwrap_or((text, ""));
    match what {
        "x-loop" => loop {
            black_box(());
        },
        "x-recurse" => {
            black_box(deeper(1));
        }
        "x-trap" => core::arch::wasm32::unreachable(),
        // So many MiB, and keeps them.
        "x-memory" => {
            let len = how.parse::<usize>().expect("a number") << 20;
            std::mem::forget(black_box(vec![1_u8; len]));
        }
        _ => {}
    }
}

/// Has the processor to itself for so long.
pub fn work(ms: u64) {
    let until = time::now() + ms;
    while time::now() < until {
        black_box(());
    }
}

#[expect(unconditional_recursion, reason = "that is what it is for")]
fn deeper(depth: u64) -> u64 {
    let room = black_box([depth; 32]);
    deeper(depth + 1) + room[7]
}
