//! Pages whose code calls the client again and again and does nothing else.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use parties_plugin_host::client::{OpenPage, PageEnd, PageHost};
use parties_plugin_host::limits::PAGE_FIRST_CALL;

use crate::made::{Bare, CALLS, NOW};
use crate::sketch::{FOREVER, Sketch, load_code, new_host, start};

/// How often in a row: as often as a function of 128 KiB has room for.
const TIMES: usize = 8000;

/// When it calls the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum When {
    Starting,
    Hearing,
}

/// A page that never stops to call this.
async fn endless(host: &PageHost, call: &str, when: When) -> Sketch {
    let code = Bare {
        call,
        times: TIMES,
        goes_on: true,
        at_the_start: when == When::Starting,
    };
    let code = load_code(host, code.component()).await.expect(call);
    let page = Sketch::with(host.open(start(code, "en")).expect("a place"));
    if when == When::Hearing {
        page.tell("now");
    }
    page
}

#[tokio::test]
async fn whatever_a_page_calls_as_it_starts_it_is_ended() {
    let host = new_host();
    let mut pages = Vec::new();
    for call in CALLS {
        pages.push((call, endless(&host, call, When::Starting).await));
    }
    for (call, mut page) in pages {
        assert_eq!(page.ended().await, PageEnd::NoAnswer, "{call}");
    }
}

/// Or each of them would take the client some time that nobody counts.
#[tokio::test]
async fn a_page_whose_messages_are_refused_wakes_nobody() {
    const REFUSED: u32 = 1000;
    let host = new_host();
    let [too_long, ..] = CALLS;
    let sends = format!("{too_long}{NOW}");
    let code = Bare {
        call: &sends,
        times: REFUSED as usize,
        goes_on: false,
        at_the_start: false,
    };
    let code = load_code(&host, code.component()).await.expect("it loads");
    let refused = Arc::new(AtomicU32::new(0));
    let looks = Arc::new(AtomicU32::new(0));
    let (counted, looked) = (Arc::clone(&refused), Arc::clone(&looks));
    let mut start = start(code, "en");
    start.now = Arc::new(move || {
        counted.fetch_add(1, Ordering::Relaxed);
        // The others are refused while somebody waits for the page.
        while looked.load(Ordering::Relaxed) == 0 {
            std::thread::yield_now();
        }
        0
    });
    let mut page = host.open(start).expect("a place");
    page.message(b"now").expect("there is room");
    let looking = Arc::clone(&looks);
    let waiting = tokio::spawn(async move {
        let mut next = Box::pin(page.next());
        let next = std::future::poll_fn(|context| {
            looking.fetch_add(1, Ordering::Relaxed);
            next.as_mut().poll(context)
        });
        next.await
    });
    let all = async {
        while refused.load(Ordering::Relaxed) < REFUSED {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::time::timeout(FOREVER, all).await.expect("in time");
    assert_eq!(looks.load(Ordering::Relaxed), 1);
    assert!(!waiting.is_finished());
    waiting.abort();
}

#[tokio::test]
async fn whatever_a_page_calls_as_it_hears_a_word_it_is_ended() {
    let host = new_host();
    for call in CALLS {
        // As in `strain`: not every time is the system away for most of it.
        let mut took = Vec::new();
        while took.last().is_none_or(|took| *took >= PAGE_FIRST_CALL / 2) {
            assert!(took.len() < 5, "{call} took {took:?}");
            let mut page = endless(&host, call, When::Hearing).await;
            assert_eq!(page.ended().await, PageEnd::NoAnswer, "{call}");
            took.push(page.page.usage().processor);
        }
    }
}

/// A page that asks for the time in a client that takes long to say it, and
/// how often it asked. It would do so 8,000 times in one slice.
async fn slow(host: &PageHost, when: When) -> (OpenPage, Arc<AtomicU32>) {
    let code = Bare {
        call: NOW,
        times: TIMES,
        goes_on: false,
        at_the_start: when == When::Starting,
    };
    let code = load_code(host, code.component()).await.expect("it is one");
    let asked = Arc::new(AtomicU32::new(0));
    let counted = Arc::clone(&asked);
    let mut start = start(code, "en");
    start.now = Arc::new(move || {
        counted.fetch_add(1, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(2));
        0
    });
    let page = host.open(start).expect("a place");
    if when == When::Hearing {
        page.message(b"now").expect("there is room");
    }
    (page, asked)
}

#[tokio::test]
async fn the_time_the_client_takes_for_a_page_is_time_of_the_page() {
    let host = new_host();
    let starting = slow(&host, When::Starting).await;
    let hearing = slow(&host, When::Hearing).await;
    for (when, (page, asked)) in [(When::Starting, starting), (When::Hearing, hearing)] {
        let end = Sketch::with(page).ended().await;
        assert_eq!(end, PageEnd::NoAnswer, "{when:?}");
        let asked = asked.load(Ordering::Relaxed);
        assert!((asked as usize) < TIMES, "{when:?}");
    }
}

#[tokio::test]
async fn a_page_that_only_calls_the_client_is_closed_in_the_middle() {
    let host = new_host();
    for when in [When::Starting, When::Hearing] {
        let (page, asked) = slow(&host, when).await;
        let begun = async {
            while asked.load(Ordering::Relaxed) == 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        begun.await;
        let end = Sketch::with(page).close().await;
        // It may have run out of time before it heard.
        assert!(matches!(end, PageEnd::Closed | PageEnd::NoAnswer), "{end}");
        let asked = asked.load(Ordering::Relaxed);
        assert!((asked as usize) < TIMES, "{when:?}");
    }
}
