//! The table of ends, row by row, and how often a page is opened again.

use proptest::prelude::*;

use super::*;

const RUNS: Known = Known {
    runs: true,
    news: 1,
};
const GONE: Known = Known {
    runs: false,
    news: 1,
};
/// As long as the first wait, and no wait of the server.
const FIRST: Next = Next::Ask(PAGE_RETRY_MIN);

fn said(reason: i32) -> StreamEnd {
    StreamEnd::Said(PageEnd {
        reason,
        retry_after_ms: 0,
    })
}

fn after(end: &StreamEnd, known: Known) -> Next {
    let mut life = Life::default();
    assert_eq!(life.asked(known), Next::Ask(Duration::ZERO));
    life.ended(end, None, known)
}

#[test]
fn every_reason_has_its_row() {
    use PageEndReason as Reason;

    for (reason, next) in [
        (Reason::NotFound, Next::Over(PageOver::NotFound)),
        (Reason::NotAllowed, Next::Over(PageOver::NotAllowed)),
        (Reason::Over, Next::Over(PageOver::Ended)),
        (Reason::Busy, Next::Over(PageOver::Busy)),
        (Reason::Unspecified, Next::Over(PageOver::Busy)),
        (Reason::Broken, Next::Over(PageOver::Broken)),
        (Reason::NotRunning, FIRST),
        (Reason::Restarted, FIRST),
        (Reason::TooSlow, FIRST),
        (Reason::RateLimited, Next::Ask(RATE_RETRY_UNSAID)),
    ] {
        assert_eq!(after(&said(reason.into()), RUNS), next, "{reason:?}");
    }
    // One of a later version.
    assert_eq!(after(&said(77), RUNS), Next::Over(PageOver::Busy));
    for reason in [Reason::NotRunning, Reason::Restarted] {
        assert_eq!(after(&said(reason.into()), GONE), Next::Wait, "{reason:?}");
    }
}

#[test]
fn every_end_without_a_reason_has_its_row() {
    use StreamResetCode as Code;

    for (end, next) in [
        (StreamEnd::Reset(Some(Code::Cancelled)), FIRST),
        (StreamEnd::Reset(Some(Code::LimitExceeded)), FIRST),
        (
            StreamEnd::Reset(Some(Code::NotAllowed)),
            Next::Over(PageOver::NotAllowed),
        ),
        (
            StreamEnd::Reset(Some(Code::Malformed)),
            Next::Over(PageOver::Broken),
        ),
        (
            StreamEnd::Reset(Some(Code::UnknownStreamType)),
            Next::Over(PageOver::Busy),
        ),
        (StreamEnd::Reset(None), Next::Over(PageOver::Busy)),
        (StreamEnd::Silence, FIRST),
        (StreamEnd::BrokeRule, Next::Over(PageOver::ServerFault)),
    ] {
        assert_eq!(after(&end, RUNS), next, "{end:?}");
    }
}

#[test]
fn a_page_is_opened_again_when_it_is_told_to() {
    for (named, wait) in [
        (0, RATE_RETRY_UNSAID),
        (1, PAGE_RETRY_MIN),
        (700, Duration::from_millis(700)),
        (u32::MAX, RATE_RETRY_MAX),
    ] {
        let end = StreamEnd::Said(PageEnd {
            reason: PageEndReason::RateLimited.into(),
            retry_after_ms: named,
        });
        assert_eq!(after(&end, RUNS), Next::Ask(wait), "{named}");
    }
}

/// How long a page waits each time it ended so, until it is over.
fn waits(life: &mut Life, end: &StreamEnd, lasted: Option<Duration>) -> Vec<Duration> {
    let mut waits = Vec::new();
    for news in 2..100 {
        match life.ended(end, lasted, Known { runs: true, news }) {
            Next::Ask(wait) => waits.push(wait),
            Next::Over(why) => {
                assert_eq!(why, PageOver::GaveUp);
                return waits;
            }
            Next::Wait => panic!("the plugin runs"),
        }
    }
    panic!("it goes on for ever");
}

#[test]
fn the_waits_grow_and_so_often_it_is_tried_and_no_more() {
    let grown: Vec<Duration> = [250, 500, 1000, 2000, 4000, 8000, 16_000, 30_000]
        .map(Duration::from_millis)
        .into();
    assert_eq!(grown.len(), MAX_PAGE_ATTEMPTS as usize);
    let restarted = said(PageEndReason::Restarted.into());
    for end in [&StreamEnd::Silence, &restarted] {
        assert_eq!(waits(&mut Life::default(), end, None), grown);
    }
    // One that opens each time and does not stay is no better.
    let short = PAGE_STAYED.checked_sub(Duration::from_millis(1));
    assert_eq!(waits(&mut Life::default(), &restarted, short), grown);

    // One that stayed has all of them again.
    let mut life = Life::default();
    for _ in 0..3 {
        assert_ne!(life.ended(&restarted, short, RUNS), Next::Wait);
    }
    assert_eq!(life.ended(&restarted, Some(PAGE_STAYED), RUNS), FIRST);
    assert_eq!(waits(&mut life, &restarted, None), grown[1..]);
}

/// A new connection is no attempt, and gives none back that was answered.
#[test]
fn a_new_connection_leaves_the_attempts_as_they_are() {
    let mut life = Life::default();
    let short = PAGE_STAYED.checked_sub(Duration::from_millis(1));
    for _ in 1..MAX_PAGE_ATTEMPTS {
        life.ended(&StreamEnd::Silence, None, RUNS);
        // It opened, and that was not enough.
        life.disconnected(short);
        assert_eq!(life.connected(RUNS), Next::Ask(Duration::ZERO));
    }
    let last = life.ended(&StreamEnd::Silence, None, RUNS);
    assert_eq!(last, Next::Ask(PAGE_RETRY_MAX));
    life.disconnected(Some(Duration::ZERO));
    assert_eq!(life.connected(RUNS), Next::Ask(Duration::ZERO));
    let end = life.ended(&StreamEnd::Silence, None, RUNS);
    assert_eq!(end, Next::Over(PageOver::GaveUp));
}

/// However often the connection is lost, whatever was the matter with the
/// plugin meanwhile: the first time on a connection comes at once and is none
/// of the attempts.
#[test]
fn a_page_comes_back_with_as_many_connections_as_there_are() {
    let known = |runs, news| Known { runs, news };
    let mut life = Life::default();
    let mut news = 0;
    life.asked(known(true, news));
    for _ in 0..3 * MAX_PAGE_ATTEMPTS {
        // The plugin runs when the session is back. That it does is news.
        news += 1;
        life.disconnected(Some(Duration::ZERO));
        assert_eq!(life.connected(known(true, news)), Next::Ask(Duration::ZERO));
        // It does not run yet.
        news += 1;
        life.disconnected(Some(Duration::ZERO));
        assert_eq!(life.connected(known(false, news)), Next::Wait);
        assert_eq!(life.waits(known(false, news)), None);
        news += 1;
        let runs = life.waits(known(true, news));
        assert_eq!(runs, Some(Next::Ask(Duration::ZERO)));
        // And the connection goes again while it is waited for.
        news += 1;
        life.disconnected(None);
        assert_eq!(life.connected(known(false, news)), Next::Wait);
        life.disconnected(None);
    }
    assert_eq!(life.ended(&StreamEnd::Silence, None, RUNS), FIRST);
}

/// The first time on a connection is one. The plugin that is started again on
/// it is an attempt like any other.
#[test]
fn a_plugin_that_starts_again_on_the_new_connection_counts() {
    let known = |runs, news| Known { runs, news };
    let mut life = Life::default();
    life.asked(known(true, 0));
    life.disconnected(None);
    assert_eq!(life.connected(known(false, 1)), Next::Wait);
    assert_eq!(life.waits(known(true, 2)), Some(Next::Ask(Duration::ZERO)));
    let restarted = said(PageEndReason::Restarted.into());
    let open = Some(Duration::ZERO);
    assert_eq!(life.ended(&restarted, open, known(false, 2)), Next::Wait);
    assert_eq!(life.waits(known(true, 3)), Some(FIRST));
    assert_eq!(life.ended(&restarted, open, known(false, 3)), Next::Wait);
    let second = Some(Next::Ask(2 * PAGE_RETRY_MIN));
    assert_eq!(life.waits(known(true, 4)), second);
}

/// A server that is shut down may end the page first, and take the connection
/// away before it answers the page that is asked for again.
#[test]
fn an_attempt_the_connection_took_with_it_is_given_back() {
    let mut life = Life::default();
    let restarted = said(PageEndReason::Restarted.into());
    for _ in 0..3 * MAX_PAGE_ATTEMPTS {
        life.asked(RUNS);
        assert_eq!(life.ended(&restarted, Some(Duration::ZERO), RUNS), FIRST);
        life.disconnected(None);
    }
    assert_eq!(life.attempts, 0);
    // It is given back once.
    life.attempts = 3;
    life.disconnected(None);
    assert_eq!(life.attempts, 3);
    life.attempts = 0;
    // One that was answered is not.
    let not_running = said(PageEndReason::NotRunning.into());
    life.asked(RUNS);
    assert_eq!(life.ended(&not_running, None, RUNS), FIRST);
    assert_eq!(life.ended(&not_running, None, RUNS), Next::Wait);
    life.disconnected(None);
    life.asked(RUNS);
    let second = life.ended(&not_running, None, RUNS);
    assert_eq!(second, Next::Ask(2 * PAGE_RETRY_MIN));
}

#[test]
fn a_page_that_stayed_has_all_attempts_again_when_its_connection_is_lost() {
    let mut life = Life::default();
    let short = PAGE_STAYED.checked_sub(Duration::from_millis(1));
    for (lasted, next) in [
        (short, Next::Over(PageOver::GaveUp)),
        (Some(PAGE_STAYED), FIRST),
    ] {
        life.attempts = MAX_PAGE_ATTEMPTS;
        life.disconnected(lasted);
        life.connected(RUNS);
        assert_eq!(life.ended(&StreamEnd::Silence, None, RUNS), next);
    }
}

/// There is no order between the end of a page and what the client learns of
/// its plugin.
#[test]
fn it_asks_once_by_itself_and_once_for_every_news() {
    let not_running = said(PageEndReason::NotRunning.into());
    let mut life = Life::default();
    life.asked(RUNS);
    // The client may know less than the server, or the news may have been here
    // first.
    assert!(matches!(life.ended(&not_running, None, RUNS), Next::Ask(_)));
    // Now the news is still on its way.
    assert_eq!(life.ended(&not_running, None, RUNS), Next::Wait);
    assert_eq!(life.waits(RUNS), None);
    // It is said to be gone, and that is no reason to ask.
    assert_eq!(life.waits(GONE), None);
    let again = Known {
        runs: true,
        news: 2,
    };
    assert!(matches!(life.waits(again), Some(Next::Ask(_))));
    // Two came while it was asked for: that is one more.
    let more = Known {
        runs: true,
        news: 4,
    };
    assert!(matches!(life.ended(&not_running, None, more), Next::Ask(_)));
    assert!(matches!(life.ended(&not_running, None, more), Next::Ask(_)));
    assert_eq!(life.ended(&not_running, None, more), Next::Wait);

    // One that opened may ask by itself again when it ends.
    let restarted = said(PageEndReason::Restarted.into());
    let opened = Some(Duration::ZERO);
    assert!(matches!(life.ended(&restarted, opened, more), Next::Ask(_)));
}

proptest! {
    /// Whatever a server ends it with and whatever is said of the plugin: a
    /// page that never stays is asked for so often and then no more, and once
    /// more for every connection.
    #[test]
    fn no_page_is_asked_for_for_ever(
        ends in prop::collection::vec((0..14_i32, any::<bool>(), 0..3_u64, any::<bool>()), 200)
    ) {
        let mut life = Life::default();
        let mut news = 0;
        let (mut asked, mut connections) = (0, 0);
        life.asked(Known::default());
        for (reason, runs, more, opened) in ends {
            news += more;
            let known = Known { runs, news };
            let lasted = opened.then_some(Duration::ZERO);
            let next = if reason >= 12 {
                connections += 1;
                life.disconnected(lasted);
                life.connected(known)
            } else {
                let end = if reason == 11 { StreamEnd::Silence } else { said(reason) };
                life.ended(&end, lasted, known)
            };
            let next = if next == Next::Wait { life.waits(known).unwrap_or(next) } else { next };
            match next {
                Next::Ask(Duration::ZERO) => asked += 1,
                Next::Ask(wait) => {
                    prop_assert!((PAGE_RETRY_MIN..=PAGE_RETRY_MAX).contains(&wait));
                    asked += 1;
                }
                Next::Wait => {}
                Next::Over(_) => break,
            }
        }
        // Each connection may take one with it that is given back.
        prop_assert!(asked <= MAX_PAGE_ATTEMPTS + 2 * connections);
    }
}
