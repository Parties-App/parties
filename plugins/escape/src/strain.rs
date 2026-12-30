//! Takes as much as it can get: memory, tasks, whatever the host keeps for it,
//! and time.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use wasip2::clocks::monotonic_clock::subscribe_duration;
use wasip2::filesystem::types::{Descriptor, DirectoryEntryStream, OpenFlags};
use wasip2::io::poll::Pollable;
use wasip2::io::streams::InputStream;
use wasip2::random::random::get_random_bytes;

use crate::bindings::wasi::clocks::monotonic_clock::{now, wait_for};
use crate::bindings::wasi::filesystem::types::DirectoryEntry;
use crate::files::root;
use crate::{name, number};
use wit_bindgen::StreamReader;

const MIB: usize = 1024 * 1024;
const MILLISECOND: u64 = 1_000_000;
const HOUR: u64 = 3600 * 1000 * MILLISECOND;

/// What is kept between two messages.
#[derive(Default)]
pub struct Held {
    memory: Vec<Vec<u8>>,
    timers: Vec<Pollable>,
    files: Vec<Descriptor>,
    streams: Vec<InputStream>,
    lists: Vec<DirectoryEntryStream>,
    newer_lists: Vec<StreamReader<DirectoryEntry>>,
}

pub async fn strain(held: &mut Held, words: &[&str]) -> String {
    match words {
        ["loop"] => loop {
            std::hint::spin_loop();
        },
        ["sleep"] => {
            sleep_forever().await;
            String::new()
        }
        // Milliseconds it really ran of so many.
        ["run", length] => ran(number(length)).to_string(),
        ["memory", most] => {
            for done in 0..number(most) {
                let mut part = Vec::new();
                if part.try_reserve_exact(MIB).is_err() {
                    return format!("{done} then refused");
                }
                part.resize(MIB, 1);
                held.memory.push(part);
            }
            (*most).to_owned()
        }
        ["tasks", count] => {
            let waits = (0..number(count)).map(|_| Box::pin(wait_for(HOUR)) as Wait);
            let mut waits: Vec<_> = waits.collect();
            Started(&mut waits).await;
            wait_for(MILLISECOND).await;
            waits.len().to_string()
        }
        ["timers", count] => {
            for _ in 0..number(count) {
                held.timers.push(subscribe_duration(HOUR));
            }
            held.timers.len().to_string()
        }
        ["files", count] => {
            for _ in 0..number(count) {
                match crate::files::open_again("held", OpenFlags::CREATE) {
                    Ok(file) => held.files.push(file),
                    Err(error) => return format!("{} then {}", held.files.len(), name(&error)),
                }
            }
            held.files.len().to_string()
        }
        // The descriptor is let go, and the stream still has the file.
        ["streams", count] => {
            for _ in 0..number(count) {
                let stream = crate::files::open_again("held", OpenFlags::CREATE)
                    .and_then(|file| file.read_via_stream(0));
                match stream {
                    Ok(stream) => held.streams.push(stream),
                    Err(error) => return format!("{} then {}", held.streams.len(), name(&error)),
                }
            }
            held.streams.len().to_string()
        }
        ["newer-lists", count] => {
            for _ in 0..number(count) {
                match crate::files::begin_list().await {
                    Ok(list) => held.newer_lists.push(list),
                    Err(error) => {
                        return format!("{} then {}", held.newer_lists.len(), name(&error));
                    }
                }
            }
            held.newer_lists.len().to_string()
        }
        ["lists", count] => {
            for _ in 0..number(count) {
                match root().read_directory() {
                    Ok(list) => held.lists.push(list),
                    Err(error) => return format!("{} then {}", held.lists.len(), name(&error)),
                }
            }
            held.lists.len().to_string()
        }
        ["let-go"] => {
            *held = Held::default();
            "ok".to_owned()
        }
        // An address behind all the memory it may have.
        ["wild"] => {
            let nowhere = std::ptr::without_provenance::<u8>(usize::MAX - MIB);
            // SAFETY: none, on purpose: the sandbox has to end the plugin.
            unsafe { nowhere.read_volatile() }.to_string()
        }
        ["random", count] => get_random_bytes(number(count)).len().to_string(),
        ["print", count, len] => {
            let line = "x".repeat(number(len) as usize);
            for _ in 0..number(count) {
                println!("{line}");
            }
            "ok".to_owned()
        }
        ["page", megabytes] => {
            // One call with more than any call may hand over.
            let ids = vec![1; number(megabytes) as usize * MIB / 8];
            crate::party::members(&ids).to_string()
        }
        _ => format!("it does not strain {words:?}"),
    }
}

pub async fn sleep_forever() {
    loop {
        wait_for(HOUR).await;
    }
}

/// Runs without a pause for so many milliseconds, and answers for how many of
/// them it had the processor.
fn ran(length: u64) -> u64 {
    let start = now();
    let (mut last, mut ran) = (start, 0);
    while last < start + length * MILLISECOND {
        let next = now();
        // A longer gap is one in which it did not run.
        if next - last < 5 * MILLISECOND {
            ran += next - last;
        }
        last = next;
    }
    ran / MILLISECOND
}

type Wait = Pin<Box<dyn Future<Output = ()>>>;

/// Starts all of these and waits for none.
struct Started<'a>(&'a mut Vec<Wait>);

impl Future for Started<'_> {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        for wait in self.0.iter_mut() {
            let _ = wait.as_mut().poll(context);
        }
        Poll::Ready(())
    }
}
