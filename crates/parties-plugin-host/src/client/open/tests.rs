use std::pin::pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::{Context as TaskContext, Poll, Wake, Waker};

use parties_plugin_api::page::{Element, Node, Style};
use parties_proto::limits::{MAX_PAGE_REQUEST_LEN, PAGE_TAKEN_AT_LEAST};

use super::*;
use crate::client::desk::tests::context;

/// Counts how often it is woken.
#[derive(Default)]
struct Wakes(AtomicU32);

impl Wake for Wakes {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

/// A page without code: what it says comes from the test.
fn page() -> OpenPage {
    let shared = Arc::new(Shared::new(context("en")));
    assert!(shared.next().is_some());
    OpenPage {
        shared,
        shown: Arc::default(),
        memory: Arc::new(Memory::new(0)),
        ran: Arc::default(),
    }
}

/// How often whoever waits is woken while the page does this, and whether it
/// hears of something then.
fn heard(page: &mut OpenPage, does: impl Fn(&Shared)) -> (u32, bool) {
    let shared = Arc::clone(&page.shared);
    let wakes = Arc::new(Wakes::default());
    let waker = Waker::from(Arc::clone(&wakes));
    let mut context = TaskContext::from_waker(&waker);
    let mut next = pin!(page.next());
    assert!(next.as_mut().poll(&mut context).is_pending());
    does(&shared);
    let woken = wakes.0.load(Ordering::Relaxed);
    let is_there = matches!(next.poll(&mut context), Poll::Ready(_));
    (woken, is_there)
}

#[test]
fn what_a_page_is_refused_wakes_nobody() {
    let mut page = page();
    let too_long = vec![0; MAX_PAGE_REQUEST_LEN + 1];
    let refused = |shared: &Shared, data: &[u8], may_send: bool| {
        for _ in 0..1000 {
            assert!(!shared.say(|desk| desk.send(data, || may_send)));
        }
    };
    let silent = (0, false);
    assert_eq!(
        heard(&mut page, |shared| refused(shared, &too_long, true)),
        silent
    );
    assert_eq!(
        heard(&mut page, |shared| refused(shared, b"a", false)),
        silent
    );
    let no_sound = |shared: &Shared| assert!(!shared.say(|desk| desk.cue("deal.png")));
    assert_eq!(heard(&mut page, no_sound), silent);
    let too_soon = |shared: &Shared| assert!(!shared.say(|desk| desk.may_cue(|_| false)));
    assert_eq!(heard(&mut page, too_soon), silent);
    let nothing = |shared: &Shared| assert_eq!(shared.next(), None);
    assert_eq!(heard(&mut page, nothing), silent);
}

/// Whoever only has a hand of it finds out that there is nothing to act on.
#[test]
fn a_hand_does_nothing_to_a_page_that_is_closed_or_over() {
    let press = || Action::Pressed("press".to_owned());
    let page = page();
    let hand = page.hand();
    assert!(hand.act(press()));
    page.shared.say(|desk| desk.end = Some(PageEnd::NoAnswer));
    assert!(!hand.act(press()));
    let closed = self::page();
    let hand = closed.hand();
    drop(closed);
    assert!(!hand.act(press()));
}

#[test]
fn whatever_a_page_says_is_heard_with_one_wake() {
    let mut page = page();
    let once = (1, true);
    let sends = |shared: &Shared| assert!(shared.say(|desk| desk.send(b"a", || true)));
    assert_eq!(heard(&mut page, sends), once);
    let cues = |shared: &Shared| assert!(shared.say(|desk| desk.cue("deal.wav")));
    assert_eq!(heard(&mut page, cues), once);
    let fails = |shared: &Shared| shared.say(|desk| desk.fault(PageFault::TooManyNodes(9)));
    assert_eq!(heard(&mut page, fails), once);
    // Enough for the server to be told of it.
    let takes = |shared: &Shared| {
        shared
            .tell(|desk| desk.message(&vec![0; PAGE_TAKEN_AT_LEAST]))
            .expect("there is room");
        assert!(shared.next().is_some());
    };
    assert_eq!(heard(&mut page, takes), once);
    let nodes = vec![Node {
        key: "root".to_owned(),
        name: None,
        element: Element::Row,
        style: Style::default(),
        children: Vec::new(),
    }];
    let drawn = Page::check(nodes).expect("a page");
    let draws = |shared: &Shared| shared.say(|desk| desk.publish(drawn.clone()));
    assert_eq!(heard(&mut page, draws), once);
    let ends = |shared: &Shared| shared.say(|desk| desk.end = Some(PageEnd::NoAnswer));
    assert_eq!(heard(&mut page, ends), once);
}
