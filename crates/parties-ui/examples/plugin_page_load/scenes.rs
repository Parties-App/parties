//! What scenes cost the window: with pages that come as fast as they can, and in
//! the pictures in which something is on its way.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use parties_plugin_api::page::Page;
use parties_ui::fixtures::plugin_pages::moving::{busy, full_table, rings, swarm};

use super::{FRAME, HURTING_PAGES, Window, measure, share, told};

/// What lies in scenes and moves: with pages that come as fast as they can, and with
/// one that came and is on its way.
pub fn all() {
    for count in [200, 1_999] {
        measure(
            &format!("{count} things, each elsewhere"),
            HURTING_PAGES,
            |round| swarm(count, round),
        );
    }
    measure("nine seats and 52 cards", HURTING_PAGES, full_table);
    flying("nine seats and 52 cards", full_table);
    for count in [200, 256, 1_999] {
        flying(&format!("{count} things"), |round| swarm(count, round));
    }
    for every in [1, 8] {
        let name = |what: &str| format!("{what}, another page every {} ms", every * 33);
        share(&name("nine seats and 52 cards"), 1, |board, round| {
            if round % every == 0 {
                board.show(&full_table(round / every));
            }
        });
        for (count, pages) in [(200, 1), (1_999, 1), (1_999, 4)] {
            let name = name(&format!("{count} things on each of {pages}"));
            share(&name, pages, |board, round| {
                if round % every == 0 {
                    board.show(&swarm(count, round / every));
                }
            });
        }
    }
    for count in [10, 64] {
        let page = rings(count);
        share(&format!("{count} rings that run out"), 1, |board, round| {
            if round == 0 {
                board.show(&page);
            }
        });
    }
    all_that_goes_on();
}

/// 64 of each of what goes on by itself, and each member begins or ends to speak
/// every 33 ms.
fn all_that_goes_on() {
    let page = busy(64);
    share("64 members, clocks, bars and rings", 1, |board, round| {
        if round == 0 {
            board.show(&page);
        }
        let speaking = (1..=64).filter(|_| round % 2 == 0);
        board.set_speaking(speaking.collect());
    });
}

/// The frames in which what moves is on its way, each 60th of a second.
fn flying(name: &str, page: impl Fn(u32) -> Arc<Page>) {
    let mut window = Window::alone();
    window.show(&page(0));
    window.show(&page(1));
    let mut frames = Vec::new();
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_millis(200) {
        let took = window.frame(Instant::now());
        frames.push(took);
        std::thread::sleep(FRAME.saturating_sub(took));
    }
    println!("{name} on their way: a frame {}", told(&mut frames));
}
