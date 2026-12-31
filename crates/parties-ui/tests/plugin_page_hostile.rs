//! A page that is made to hurt: as many nodes as there can be, as deep as they
//! can lie, of all that costs most. That it is drawn at all is what is tested
//! here; how long it takes is measured (`examples/plugin_page_load.rs`).

mod common;

use std::time::{Duration, Instant};

use common::page::PageHarness;
use parties_plugin_api::{
    limits::{MAX_PAGE_DEPTH, MAX_PAGE_NODES},
    page::Picture,
};
use parties_ui::fixtures::plugin_pages::{
    Thing, cover,
    hostile::{Hurt, all_moving, deep, full_of_text, long_list, one_picture_everywhere},
};

#[test]
fn a_deep_page_is_drawn_whatever_its_lengths_are() {
    let page = deep(Hurt::Content, 0);
    assert!(page.nodes().len() + 40 > MAX_PAGE_NODES);
    let mut harness = PageHarness::new(Thing::row("before"));
    for hurt in Hurt::ALL {
        harness.show_page(deep(hurt, 0));
        harness.show_page(deep(hurt, 1));
        // The last thing at the end of the last branch.
        assert_eq!(harness.text("text 63"), "63 1", "{hurt:?}");
        for key in ["root", "0 0", "63 29", "text 63"] {
            let bounds = harness.bounds(key);
            assert!(
                bounds.iter().all(|side| side.is_finite()),
                "{hurt:?} {key} {bounds:?}"
            );
        }
    }
    assert_eq!(MAX_PAGE_DEPTH, 32);
}

#[test]
fn pages_that_have_nothing_in_common_follow_each_other() {
    let mut harness = PageHarness::new(Thing::row("before"));
    for round in 0..3 {
        harness.show_page(deep(Hurt::Mixed, round));
        harness.show_page(long_list(round, 249));
    }
    assert_eq!(harness.text("artist 0"), "Played 2 times");
    assert!(!harness.exists("text 63"));
}

#[test]
fn as_much_text_as_there_can_be_is_drawn() {
    let mut harness = PageHarness::new(Thing::row("before"));
    harness.show_page(full_of_text(1));
    assert!(harness.text("text 0").starts_with("104 wide words"));
    assert!(harness.bounds("text 259")[3] > 100.0);
}

#[test]
fn of_many_clocks_only_so_many_are_drawn_at_once() {
    let mut harness = PageHarness::new(Thing::row("before"));
    harness.show_page(all_moving());
    let mut shown = harness.read();
    let mut most = 0;
    for _ in 0..120 {
        harness.advance(17);
        let now = harness.read();
        let changed = shown.iter().zip(&now).filter(|(was, is)| was != is).count();
        most = most.max(changed);
        shown = now;
    }
    assert!((1..=64).contains(&most), "{most} at once");
    // And each has its turn: 2.04 s have gone by, and none is as it was.
    let is_late = |text: &&String| ***text != *"0:01" && ***text != *"0:02";
    assert_eq!(shown.iter().filter(is_late).count(), 0);
}

#[test]
fn one_picture_in_two_thousand_places_is_made_in_a_few_sizes() {
    let mut harness = PageHarness::new(Thing::row("before"));
    harness.show_page(one_picture_everywhere("it.png"));
    let picture = Picture::Packed("it.png".to_owned());
    let file = cover(200, [250, 10, 10], [250, 10, 10]);
    harness.board.set_picture(&picture, Some(file));
    // The four largest of the fifty.
    let all: usize = (56..60).map(|side| side * side * 4).sum();
    let started = Instant::now();
    while harness.board.picture_bytes() != all {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "they never came"
        );
        std::thread::sleep(Duration::from_millis(2));
        harness.pass();
    }
}

#[test]
fn a_page_of_other_texts_has_the_next_one_wait_longer() {
    let mut harness = PageHarness::new(Thing::row("before"));
    harness.show_page(full_of_text(0));
    harness.show_page(full_of_text(1));
    // Breaking the lines of 256 KiB takes some 28 ms.
    assert!(
        harness.rest >= Duration::from_millis(80),
        "{:?}",
        harness.rest
    );
}

#[test]
fn changes_that_lie_deep_have_the_next_page_wait_longer() {
    let mut harness = PageHarness::new(Thing::row("before"));
    harness.show_page(deep(Hurt::Nothing, 0));
    harness.show_page(deep(Hurt::Nothing, 1));
    // Sixty-four of them take some 15 ms.
    assert!(
        harness.rest >= Duration::from_millis(40),
        "{:?}",
        harness.rest
    );
}
