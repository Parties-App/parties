//! What a hand costs: a full table, and twenty who watch.

use std::time::Instant;

use super::support::{Game, deal_next};
use crate::table::PAUSE_MS;

/// Nobody folds and nobody raises: every street has nine turns.
#[test]
fn a_long_hand_of_nine_with_twenty_watchers() {
    let mut game = Game::of(9, &[]);
    for member in 10..30 {
        game.open(member);
    }
    game.pass(PAUSE_MS - 1);
    for page in game.pages.values_mut() {
        page.told.drain(..page.told.len() - 1);
    }
    deal_next([], 7);

    let start = Instant::now();
    game.pass(1);
    while game.runs() {
        let state = game.state();
        let table = state.hand.expect("a hand").seen.table;
        let poker_rules::Stage::Next(choices) = table.stage else {
            break;
        };
        match choices.call {
            0 => game.check(),
            _ => game.call(),
        }
        // Each of them has pressed four times: nobody is stopped.
    }
    let took = start.elapsed();

    let lens = game.pages.values().flat_map(|page| &page.told[1..]);
    let lens: Vec<_> = lens
        .map(|state| postcard::to_allocvec(state).expect("written").len())
        .collect();
    let (bytes, messages) = (lens.iter().sum::<usize>(), lens.len());
    let most = lens.iter().max().expect("it was told");
    println!(
        "a hand of nine with 36 turns, 29 pages: {messages} messages, {bytes} bytes, {} to each page, \
         {most} the longest; {took:?} with both ends of it",
        bytes / 29
    );
    // The blinds and the cards, and then every turn.
    assert_eq!(messages, 29 * 37);
    // A page gets 128 KiB a second: a hand has to be far below it.
    assert!(bytes / 29 < 32 * 1024, "{bytes}");
}
