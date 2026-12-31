//! Pages that do their worst, and others beside them that notice nothing.

use std::sync::Arc;
use std::time::{Duration, Instant};

use parties_plugin_api::page::Action;
use parties_plugin_host::client::{Next, PageEnd};
use parties_plugin_host::limits::{MAX_HOST_PAGES, MAX_PAGE_ACTIONS, PAGE_FIRST_CALL};
use parties_proto::plugins::page::PageError;

use crate::sketch::{FOREVER, Sketch, load, new_host, start};

/// The end of a page that is told this.
async fn end_of(text: &str) -> PageEnd {
    let mut sketch = Sketch::open().await;
    sketch.news().await;
    // What it said before is not lost with it.
    sketch.tell("time");
    sketch.tell(text);
    assert_eq!(sketch.message().await, crate::sketch::NOW.to_string());
    sketch.ended().await
}

#[tokio::test]
async fn a_page_that_breaks_off_ends_with_a_reason() {
    assert_eq!(end_of("x-loop").await, PageEnd::NoAnswer);
    let recursion = end_of("x-recurse").await;
    assert!(matches!(recursion, PageEnd::BrokeOff(_)), "{recursion}");
    let PageEnd::BrokeOff(trap) = end_of("x-trap").await else {
        panic!("it did not break off");
    };
    assert!(trap.contains("unreachable"), "{trap}");
    // One that stays within it takes as much as it likes.
    let mut sketch = Sketch::open().await;
    sketch.tell("x-memory 30");
    sketch.settled().await;
    let PageEnd::BrokeOff(memory) = end_of("x-memory 32").await else {
        panic!("it did not break off");
    };
    assert!(
        memory.contains("more than its 32 MiB of memory"),
        "{memory}"
    );
}

#[tokio::test]
async fn a_page_that_does_not_come_to_its_first_answer_ends() {
    let host = new_host();
    let code = load(&host).await;
    let begin = Instant::now();
    let page = host.open(start(code, "x-loop")).expect("a page");
    assert_eq!(Sketch::with(page).ended().await, PageEnd::NoAnswer);
    // It has two seconds, of which one is saved up and the other comes at a
    // quarter of a core.
    assert!(begin.elapsed() >= Duration::from_secs(4));
}

#[tokio::test]
async fn only_the_first_call_has_two_seconds() {
    // Whoever had them took them all, for that is counted in slices. One that
    // has a tenth of a second took less, unless the system was away for most of
    // the time, which it is not every time.
    for _ in 0..5 {
        let mut sketch = Sketch::open().await;
        sketch.news().await;
        sketch.tell("x-loop");
        assert_eq!(sketch.ended().await, PageEnd::NoAnswer);
        if sketch.page.usage().processor < PAGE_FIRST_CALL / 2 {
            return;
        }
    }
    panic!("a later call has as long as the first");
}

#[tokio::test]
async fn a_fault_of_the_program_ends_the_page_and_nothing_else() {
    let host = new_host();
    let code = load(&host).await;
    let mut broken = start(code.clone(), "en");
    broken.now = Arc::new(|| panic!("a fault of ours"));
    let mut broken = Sketch::with(host.open(broken).expect("a page"));
    broken.tell("send 1 3");
    broken.tell("time");
    assert_eq!(broken.message().await, "xxx");
    assert_eq!(broken.ended().await, PageEnd::Host);
    let mut other = Sketch::with(host.open(start(code, "en")).expect("a page"));
    other.ask("time").await;
}

#[tokio::test]
async fn others_answer_while_every_other_page_does_its_worst() {
    let host = new_host();
    let code = load(&host).await;
    let attacks = [
        "x-loop",
        "x-recurse",
        "x-memory 32",
        "draw twins",
        "send 10000 100",
    ];
    let open = |language: &str| {
        let page = host.open(start(code.clone(), language));
        Sketch::with(page.expect("a place"))
    };
    let mut innocent = open("en");
    innocent.news().await;
    let attackers: Vec<_> = (1..MAX_HOST_PAGES)
        .zip(attacks.iter().cycle())
        .map(|(_, attack)| {
            let attacker = open("en");
            attacker.tell(attack);
            attacker
        })
        .collect();
    let answered = async {
        for _ in 0..20 {
            innocent.tell("draw greeting");
            innocent.ask("time").await;
        }
    };
    tokio::time::timeout(FOREVER, answered)
        .await
        .expect("it answers");
    for mut attacker in attackers {
        // Each comes to its end, by itself or because it is told to.
        let ended = async {
            loop {
                if let Next::Ended(end) = attacker.page.next().await {
                    break end;
                }
                if attacker.page.message(b"x-trap").is_err() {
                    break PageEnd::Closed;
                }
            }
        };
        tokio::time::timeout(FOREVER, ended).await.expect("it ends");
    }
}

#[tokio::test]
async fn an_endless_page_is_closed_when_nobody_wants_it() {
    let mut sketch = Sketch::open().await;
    sketch.news().await;
    sketch.tell("x-loop");
    let end = sketch.close().await;
    // It may have run out of time before it heard.
    assert!(matches!(end, PageEnd::Closed | PageEnd::NoAnswer), "{end}");
}

#[tokio::test]
async fn what_waits_for_a_page_has_a_bound() {
    let host = new_host();
    let code = load(&host).await;
    // It never comes to anything, and takes two seconds of the processor to
    // find that out, of which it has one.
    let page = host.open(start(code, "x-loop")).expect("a page");
    let press = || page.act(Action::Pressed("press".to_owned()));
    let taken = (0..1000).filter(|_| press()).count();
    assert_eq!(taken, MAX_PAGE_ACTIONS);
    let long = vec![0; 64 * 1024];
    let messages = (0..100).take_while(|_| page.message(&long).is_ok()).count();
    // The overhead of each takes the place of the fourth.
    assert_eq!(messages, 3);
    assert_eq!(page.message(&long), Err(PageError::NoRoom));
    assert_eq!(page.message(&[0; 64 * 1024 + 1]), Err(PageError::TooLong));
}
