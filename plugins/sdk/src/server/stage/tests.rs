use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::poll_fn;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use super::*;
use crate::message::{NotAMessage, Talk};
use crate::testing::{TestParty, TestServer};

struct Words;

impl Talk for Words {
    type FromPage = String;
    type FromServer = String;
}

/// How many alarms "crowd" sets.
const CROWD: u32 = 20;

/// Writes down what it hears and when, and does what it is told to.
struct Diary {
    /// The names of the events, and what was in them.
    heard: Vec<(u64, String)>,
    is_last_heard: bool,
    /// How long an alarm takes it.
    takes_ms: u64,
}

impl ServerPart for Diary {
    type Talk = Words;
    /// After how many milliseconds it is set again, and which of them it is.
    type Alarm = (u32, u32);

    fn start(party: &mut Party<Self>) -> crate::Result<Self> {
        if party.setting("broken").is_some() {
            Err("it is broken")?;
        }
        if party.setting("impatient").is_some() {
            party.wake_at((0, 0), party.now())?;
        }
        Ok(Self {
            heard: Vec::new(),
            is_last_heard: false,
            takes_ms: 0,
        })
    }

    async fn hear(&mut self, event: EventOf<Self>, party: &mut Party<Self>) -> crate::Result {
        assert!(
            !self.is_last_heard,
            "there is nothing behind the last event"
        );
        assert!(self.heard.len() < 10_000, "there is no end to the alarms");
        let name = event.name().to_owned();
        let what = match &event {
            Event::Message(view, text) => format!("{} says {text}", view.member.id),
            Event::Garbled(view, why) => format!("{} says none: {why}", view.member.id),
            Event::Alarm((ms, number)) => format!("alarm {ms}/{number}"),
            Event::ActivityStarted(activity) => format!("{name}, resumed: {}", activity.resumed),
            _ => name,
        };
        self.heard.push((party.now(), what));
        match event {
            Event::Message(_, text) => match text.split_once(' ') {
                // "every 100": an alarm that sets itself again.
                Some(("every", ms)) => party.wake_at((ms.parse()?, 0), party.now())?,
                // "crowd 0": twenty of them at once.
                Some(("crowd", ms)) => {
                    for number in 0..CROWD {
                        party.wake_at((ms.parse()?, number), party.now())?;
                    }
                }
                // "slow 30": so long it takes from now on.
                Some(("slow", ms)) => self.takes_ms = ms.parse()?,
                Some(("fail", why)) => Err(why)?,
                Some(("start", channel)) => {
                    party
                        .start_activity(channel.parse()?, 1)
                        .map_err(|_| "no")?;
                }
                _ => {}
            },
            Event::Alarm((ms, number)) => {
                let end = party.now() + self.takes_ms;
                until(|| party.now() >= end).await;
                // One that is always due asks for a moment that is long gone, and
                // so for one before all others.
                let at = match ms {
                    0 => 0,
                    _ => party.now() + u64::from(ms),
                };
                party.wake_at((ms, number), at)?;
            }
            Event::Stopping => self.is_last_heard = true,
            _ => {}
        }
        Ok(())
    }
}

/// Waits for this. [`live_through`] lets the clock go on meanwhile.
async fn until(is_so: impl Fn() -> bool) {
    poll_fn(|_| match is_so() {
        true => Poll::Ready(()),
        false => Poll::Pending,
    })
    .await;
}

fn heard(server: &TestServer<Diary>) -> Vec<&str> {
    let heard = server.part().heard.iter();
    heard.map(|(_, what)| what.as_str()).collect()
}

#[test]
fn a_fault_is_written_down_and_the_next_event_comes() {
    let mut server = TestServer::<Diary>::new(TestParty::new());
    let activity = server.start_activity(1, 1).expect("an activity");
    let view = server.open(activity, 7);
    for text in ["fail so what", "every nothing", "hello"] {
        server.say(view, &text.to_owned());
    }
    server.say_bytes(view, &[200, 1]);
    server.close(view);
    server.say(view, &"too late".to_owned());
    let expected = [
        "configured",
        "activity started, resumed: false",
        "page opened",
        "7 says fail so what",
        "7 says every nothing",
        "7 says hello",
        &format!("7 says none: {}", NotAMessage::Garbled),
        "page closed",
    ];
    assert_eq!(heard(&server), expected);
    let log = server.party().log();
    assert_eq!(log[0], "message of a page: so what");
    assert!(
        log[1].starts_with("message of a page: invalid digit"),
        "{log:?}"
    );
    assert_eq!(log.len(), 2);
}

#[test]
fn what_is_in_the_party_is_known_until_it_is_gone() {
    let mut server = TestServer::<Diary>::new(TestParty::new().channel(2, "Chat", false));
    let first = server.start_activity(1, 1).expect("an activity");
    let view = server.open(first, 1);
    server.say(view, &"start 2".to_owned());
    let party = &server.stage_for_tests().party;
    let second = party
        .activities()
        .find(|one| one.channel == 2)
        .expect("it is there");
    assert_eq!(party.activity(second.id), Some(second));
    assert_eq!(party.views_of(first).len(), 1);
    assert!(party.views_of(second.id).is_empty());

    server.end_activity(first);
    let party = &server.stage_for_tests().party;
    assert_eq!(party.activities().count(), 1);
    assert!(party.views_of(first).is_empty());
    assert_eq!(heard(&server)[5..], ["page closed", "activity ended"]);

    server.restart();
    assert_eq!(
        heard(&server),
        ["configured", "activity started, resumed: true"]
    );
}

#[test]
fn a_part_that_does_not_start_says_why() {
    let broken = crate::server::Value::Toggle(true);
    let party = TestParty::new().setting("broken", broken);
    let started = TestServer::<Diary>::try_new(party);
    assert_eq!(started.err().as_deref(), Some("it is broken"));
}

#[test]
fn time_passes_from_alarm_to_alarm() {
    let mut server = TestServer::<Diary>::new(TestParty::new());
    let activity = server.start_activity(1, 1).expect("an activity");
    let view = server.open(activity, 1);
    let begin = server.party().now();
    server.say(view, &"every 300".to_owned());
    server.say(view, &"every 1000".to_owned());
    server.pass(1000);
    let rings = server.part().heard.iter();
    let rings = rings.filter(|(_, what)| what.starts_with("alarm"));
    let rings: Vec<_> = rings
        .map(|(at, what)| (at - begin, what.as_str()))
        .collect();
    let expected = [
        (0, "alarm 300/0"),
        (0, "alarm 1000/0"),
        (300, "alarm 300/0"),
        (600, "alarm 300/0"),
        (900, "alarm 300/0"),
        (1000, "alarm 1000/0"),
    ];
    assert_eq!(rings, expected);
}

/// A line of events as a stream of WebAssembly is one: a wait that was begun has
/// taken the event already, and who gives the wait up loses it.
struct Line {
    party: TestParty,
    /// With the times they come at.
    events: RefCell<VecDeque<(u64, Given)>>,
    /// None of them has to be waited for when its time has come.
    is_ready: bool,
}

impl Line {
    async fn next(&self) -> Option<Given> {
        poll_fn(|_| match self.events.borrow().front() {
            Some((at, _)) if *at > self.party.now() => Poll::Pending,
            _ => Poll::Ready(()),
        })
        .await;
        let taken = self.events.borrow_mut().pop_front();
        // The clock goes on only while the part stands still.
        let there_at = self.party.now() + u64::from(!self.is_ready);
        poll_fn(|_| match self.party.now() < there_at {
            true => Poll::Pending,
            false => Poll::Ready(()),
        })
        .await;
        taken.map(|(_, event)| event)
    }
}

/// Lets a server part live with these events. The clock goes on by a
/// millisecond whenever nothing is to be done, and the part is not called
/// before: what it does without waiting is done in one piece.
fn live_through(
    party: &TestParty,
    events: Vec<(u64, Given)>,
    is_ready: bool,
) -> Vec<(u64, String)> {
    let line = Rc::new(Line {
        party: party.clone(),
        events: RefCell::new(events.into()),
        is_ready,
    });
    let mut stage = Stage::<Diary>::start(party.outside()).expect("it starts");
    {
        let sleep = async |ms| {
            let end = party.now() + ms;
            poll_fn(|_| match party.now() < end {
                true => Poll::Pending,
                false => Poll::Ready(()),
            })
            .await;
        };
        let mut life = pin!(live(&mut stage, async || line.next().await, sleep));
        let mut context = Context::from_waker(Waker::noop());
        let mut patience = 1_000_000;
        while life.as_mut().poll(&mut context).is_pending() {
            party.clock_for_tests().go_to(party.now() + 1);
            patience -= 1;
            assert!(patience > 0, "it does not end");
        }
    }
    assert!(stage.part.is_last_heard);
    std::mem::take(&mut stage.part.heard)
}

fn said(view: u64, text: &str) -> Given {
    Given::ViewMessage(crate::wit::server::parties::plugin::events::ViewMessage {
        view,
        activity: 1,
        member: 0,
        data: crate::message::write(&text, 100).expect("a message"),
    })
}

fn opened(view: u64) -> Given {
    Given::ViewOpened(crate::server::View {
        id: view,
        activity: 1,
        member: TestParty::new().member(view),
        language: "en".to_owned(),
    })
}

#[test]
fn no_event_is_lost_to_an_alarm_and_no_alarm_to_an_event() {
    let mut seed = 7_u64;
    let mut any = move |below: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % below
    };
    for _ in 0..200 {
        let party = TestParty::new();
        let begin = party.now();
        let mut at = begin;
        let mut events = vec![(at, opened(3)), (at, said(3, "every 5"))];
        let mut expected = Vec::new();
        for number in 0..40 {
            at += any(8) * any(3);
            let text = format!("number {number}");
            events.push((at, said(3, &text)));
            expected.push(format!("3 says {text}"));
        }
        let end = at + 20;
        events.push((end, Given::Stopping));
        let heard = live_through(&party, events, false);
        let of_page = heard.iter().filter(|(_, what)| what.contains("number"));
        let of_page: Vec<_> = of_page.map(|(_, what)| what.clone()).collect();
        assert_eq!(of_page, expected);
        // Each ring is 5 ms behind the one before, and a little more for what is
        // done meanwhile.
        let rings = heard.iter().filter(|(_, what)| what == "alarm 5/0");
        let rings: Vec<_> = rings.map(|(at, _)| *at).collect();
        assert!(
            rings
                .windows(2)
                .all(|two| (5..=7).contains(&(two[1] - two[0]))),
            "{rings:?}"
        );
        assert!(rings.len() as u64 >= (end - begin) / 7, "{rings:?}");
    }
}

/// The server tells of a page and of an activity before anything of it.
#[test]
fn nothing_is_heard_of_what_is_not_there() {
    let party = TestParty::new();
    let begin = party.now();
    let given = [
        opened(3),
        said(4, "I am nobody"),
        Given::ViewClosed(4),
        Given::ActivityEnded(9),
        Given::Stopping,
    ];
    let given = given.into_iter().map(|event| (begin, event)).collect();
    let heard = live_through(&party, given, true);
    let heard: Vec<&str> = heard.iter().map(|(_, what)| what.as_str()).collect();
    assert_eq!(heard, ["page opened", "stopping"]);
}

/// Neither an alarm that is always due nor events without an end hold up the
/// other. On a server an event is never there at once: the part has to stand
/// still first.
#[test]
fn each_gets_its_turn() {
    for is_ready in [false, true] {
        let party = TestParty::new();
        let begin = party.now();
        let mut events = vec![(begin, opened(3)), (begin, said(3, "every 0"))];
        events.extend((0..50).map(|number| (begin, said(3, &format!("number {number}")))));
        events.push((begin, Given::Stopping));
        let heard = live_through(&party, events, is_ready);
        let count = |start: &str| {
            let heard = heard.iter().filter(|(_, what)| what.starts_with(start));
            heard.count()
        };
        assert_eq!(count("3 says number"), 50);
        assert!(count("alarm 0/") >= 50, "{}", count("alarm 0/"));
    }
}

/// A turn of the server takes 15 ms on some systems. Many alarms at one moment do
/// not wait for one each.
#[test]
fn alarms_at_one_moment_come_at_that_moment() {
    let party = TestParty::new();
    let begin = party.now();
    let events = vec![
        (begin, opened(3)),
        (begin, said(3, "crowd 50")),
        (begin + 120, Given::Stopping),
    ];
    let heard = live_through(&party, events, true);
    let rings = heard
        .iter()
        .filter(|(_, what)| what.starts_with("alarm 50/"));
    let rings: Vec<u64> = rings.map(|(at, _)| at - begin).collect();
    // Each round is all of them: the one behind the event, and two that wait.
    let expected = [0, 50, 100].map(|at| [at; CROWD as usize]);
    assert_eq!(rings, expected.concat());
}

/// As many that are always due are one round between two events.
#[test]
fn an_event_comes_after_every_round() {
    for is_ready in [false, true] {
        let party = TestParty::new();
        let begin = party.now();
        let mut events = vec![(begin, opened(3)), (begin, said(3, "crowd 0"))];
        events.extend((0..50).map(|_| (begin, said(3, "next"))));
        events.push((begin, Given::Stopping));
        let heard = live_through(&party, events, is_ready);
        let rounds = heard.split(|(_, what)| !what.starts_with("alarm 0/"));
        let rounds: Vec<usize> = rounds.map(<[_]>::len).filter(|len| *len > 0).collect();
        assert_eq!(rounds, [CROWD as usize; 51], "{is_ready}");
    }
}

/// Alarms that take long are many rounds, and an event does not wait for all of
/// them. They come in their order as if nothing had been between them.
#[test]
fn an_event_does_not_wait_for_slow_alarms() {
    const TAKES_MS: u64 = 30;
    let party = TestParty::new();
    let begin = party.now();
    let (next, stopping) = (begin + 150, begin + 1500);
    let events = vec![
        (begin, opened(3)),
        (begin, said(3, &format!("slow {TAKES_MS}"))),
        (begin, said(3, "crowd 0")),
        (next, said(3, "next")),
        (stopping, Given::Stopping),
    ];
    let heard = live_through(&party, events, false);
    for (what, at) in [("3 says next", next), ("stopping", stopping)] {
        let (came, _) = heard.iter().find(|(_, one)| one == what).expect(what);
        let late = came - at;
        assert!(late <= ROUND_MS + TAKES_MS + TURN_MS, "{what}: {late} ms");
    }
    // Each of the twenty once, and then all of them again.
    let rings = heard
        .iter()
        .filter_map(|(_, what)| what.strip_prefix("alarm 0/"));
    let rings: Vec<u32> = rings
        .map(|number| number.parse().expect("a number"))
        .collect();
    let expected: Vec<u32> = (0..CROWD).cycle().take(rings.len()).collect();
    assert_eq!(rings, expected);
    assert!(rings.len() > 2 * CROWD as usize, "{}", rings.len());
    // There is no more than one turn between two of them.
    let times = heard.iter().filter(|(_, what)| what.starts_with("alarm"));
    let times: Vec<u64> = times.map(|(at, _)| *at).collect();
    let mut pauses = times.windows(2).map(|two| two[1] - two[0]);
    assert!(pauses.all(|pause| pause <= TAKES_MS + TURN_MS), "{times:?}");
}

/// What is set for now in `start` waits until the settings can be read.
#[test]
fn no_alarm_comes_before_the_first_event() {
    let party = TestParty::new().setting("impatient", crate::server::Value::Toggle(true));
    let begin = party.now();
    let events = vec![
        (begin + 20, Given::Configured),
        (begin + 40, Given::Stopping),
    ];
    let heard = live_through(&party, events, false);
    assert_eq!(heard[0].1, "configured");
    assert_eq!(heard[1].1, "alarm 0/0");
    assert_eq!(heard.last().expect("the end").1, "stopping");
}
