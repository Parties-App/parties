//! What the client takes while pages do their worst, and what is left of them.

use parties_plugin_api::limits::{MAX_PAGE_NODES, MAX_PAGE_TEXT_LEN};
use parties_plugin_api::page::Action;
use parties_plugin_host::limits::MAX_PAGE_MEMORY_MB;
use parties_proto::limits::MAX_PAGE_MESSAGE_LEN;

use crate::alone::{is_alone, measure_alone, resident};
use crate::sketch::{Sketch, load, new_host, start};

const MIB: u64 = 1024 * 1024;

#[tokio::test]
async fn a_page_takes_its_memory_and_leaves_nothing() {
    if !is_alone() {
        return measure_alone("memory::a_page_takes_its_memory_and_leaves_nothing");
    }
    let host = new_host();
    let code = load(&host).await;
    let open = || {
        let page = host.open(start(code.clone(), "en"));
        Sketch::with(page.expect("a place"))
    };
    open().close().await;
    let before = resident();
    let taken = || resident().saturating_sub(before);
    // Its memory is full, a page with as much as one may have is shown and
    // another one waits, and as much waits for the page as may.
    let mut full = open();
    full.tell("x-memory 28");
    let long = MAX_PAGE_TEXT_LEN / 1010;
    for page in [format!("lines {MAX_PAGE_NODES}"), format!("long {long}")] {
        full.tell(&format!("draw {page}"));
        full.news().await;
    }
    full.tell("send 64 4000");
    full.tell("x-loop");
    while full.page.message(&vec![0; MAX_PAGE_MESSAGE_LEN]).is_ok() {}
    while full.page.act(Action::Pressed("k".repeat(100))) {}
    let most = u64::from(MAX_PAGE_MEMORY_MB) * MIB + 16 * MIB;
    assert!(taken() < most, "{} MiB", taken() / MIB);
    full.ended().await;
    // As much again for each page would be gigabytes by the end.
    for attack in ["x-trap", "x-memory 32", "x-recurse", "draw long 4000"] {
        for _ in 0..16 {
            let mut page = open();
            page.tell("x-memory 20");
            page.settled().await;
            page.tell(attack);
            page.ended().await;
        }
    }
    drop(full);
    assert!(taken() < 32 * MIB, "{} MiB are left", taken() / MIB);
}
