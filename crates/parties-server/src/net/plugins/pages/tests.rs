//! What the pages of a server have in common.

use parties_plugin_host::world::{Member, View};
use parties_proto::bytes::Bytes;

use super::*;
use crate::net::limits::MAX_PAGES_HELD;
use crate::net::wall_clock;

/// Two plugins with as many pages as fill the budget to the last byte. What is
/// beyond ends one page, and it does not matter whose it is.
#[tokio::test(start_paused = true)]
async fn all_pages_of_all_plugins_have_one_budget() {
    let all = AllPages::new(PartyClock::start(wall_clock()), MAX_PAGES_HELD);
    let books = [Book::new(), Book::new()];
    let open = |view: u64| {
        let book = &books[usize::try_from(view % 2).expect("a plugin")];
        book.begin(1);
        let page = Page::new(&all.budget);
        let hears = Arc::clone(&page);
        let member = Member {
            id: 1,
            name: String::new(),
        };
        let view = View {
            id: view,
            activity: 1,
            member,
            language: "en".into(),
        };
        book.open(&view, PageEar::new(move |news| hears.hear(news)));
        page
    };
    let pages: Vec<_> = (0..64).map(open).collect();
    let views: Vec<_> = (0..64).collect();
    let data = Bytes::from(vec![1; 64 * 1024 - PAGE_FRAME_OVERHEAD]);
    for _ in 0..16 {
        for book in &books {
            book.send(&views, &data);
        }
    }
    let over = async || {
        let mut over = 0;
        for page in &pages {
            let ended = tokio::time::timeout(Duration::ZERO, page.ended()).await;
            over += usize::from(ended.is_ok_and(|why| why == PageEndReason::TooSlow));
        }
        over
    };
    assert_eq!(all.budget.total(), MAX_PAGES_HELD);
    assert_eq!(over().await, 0);

    let another = open(64);
    books[0].send(&[64], &Bytes::new());
    assert_eq!(over().await, 1);
    assert_eq!(all.budget.total(), 63 * 1024 * 1024 + PAGE_FRAME_OVERHEAD);
    let ended = tokio::time::timeout(Duration::ZERO, another.ended()).await;
    assert!(ended.is_err(), "it has the least");
}
