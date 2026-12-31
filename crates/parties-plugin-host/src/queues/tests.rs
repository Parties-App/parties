mod rooms;

use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::limits::{MAX_PAGE_LEN, MAX_PAGE_MESSAGES};
use crate::world::{Member, Presence};

const HANGING: Duration = Duration::from_secs(30);

fn activity(id: ActivityId) -> Activity {
    Activity {
        id,
        channel: 1,
        started_by: 1,
        resumed: false,
    }
}

fn member(id: MemberId) -> Member {
    Member {
        id,
        name: String::new(),
    }
}

fn view(id: ViewId) -> View {
    View {
        id,
        activity: 1,
        member: member(1),
        language: "en".into(),
    }
}

fn message(view: ViewId, len: usize) -> Sent {
    Sent {
        view,
        activity: 1,
        member: 1,
        data: vec![0; len].into(),
    }
}

fn joined(id: MemberId) -> Passage {
    Passage::Joined(Presence {
        channel: 1,
        member: member(id),
    })
}

fn left(id: MemberId) -> Passage {
    Passage::Left(Presence {
        channel: 1,
        member: member(id),
    })
}

fn command(id: u64) -> Command {
    Command {
        id,
        name: "play".into(),
        arguments: String::new(),
        channel: 1,
        room: None,
        activity: None,
        member: member(1),
    }
}

/// One whose first event was taken.
fn begun(now: Instant) -> Queues {
    let mut queues = Queues::new(now);
    assert_eq!(told(&mut queues, now), ["configured"]);
    queues
}

fn word(event: &Event) -> String {
    match event {
        Event::Configured => "configured".into(),
        Event::ActivityStarted(activity) => format!("started-{}", activity.id),
        Event::ActivityEnded(id) => format!("ended-{id}"),
        Event::ViewOpened(view) => format!("opened-{}", view.id),
        Event::ViewClosed(id) => format!("closed-{id}"),
        Event::ViewMessage(message) => format!("message-{}", message.view),
        Event::VoiceJoined(presence) => format!("joined-{}", presence.member.id),
        Event::VoiceLeft(presence) => format!("left-{}", presence.member.id),
        Event::Command(command) => format!("command-{}", command.id),
        Event::ChatMessage(message) => format!("chat-{}", message.id),
        Event::Stopping => "stopping".into(),
        Event::SoundEnded(_) => "silent".into(),
    }
}

/// Everything that waits, in the order the plugin gets it.
fn told(queues: &mut Queues, now: Instant) -> Vec<String> {
    std::iter::from_fn(|| queues.take(now))
        .map(|(event, _)| word(&event))
        .collect()
}

#[test]
fn a_run_begins_with_its_settings_and_what_runs_already() {
    let now = Instant::now();
    let with_two = || {
        let mut queues = Queues::new(now);
        for id in [1, 2] {
            queues.activity_started(activity(id), now).expect("room");
        }
        queues
    };
    let mut queues = with_two();
    queues.stop(now);
    // What is asked of a plugin that has not begun waits for its first event.
    let events = told(&mut queues, now);
    assert_eq!(events, ["configured", "stopping"]);
    let mut queues = with_two();
    assert_eq!(
        told(&mut queues, now),
        ["configured", "started-1", "started-2"]
    );
}

#[test]
fn pages_take_turns_with_each_other_and_with_the_rest() {
    let now = Instant::now();
    let mut queues = begun(now);
    for id in [1, 2, 3] {
        queues.view_opened(view(id), now).expect("room");
    }
    let _ = told(&mut queues, now);
    for _ in 0..4 {
        queues.message(message(1, 1), now).expect("room");
    }
    queues.message(message(2, 1), now).expect("room");
    queues.message(message(3, 1), now).expect("room");
    queues.command(command(1), now).expect("room");
    queues.command(command(2), now).expect("room");
    // An event came last, so a page is next.
    let expected = [
        "message-1",
        "command-1",
        "message-2",
        "command-2",
        "message-3",
        "message-1",
        "message-1",
        "message-1",
    ];
    assert_eq!(told(&mut queues, now), expected);
}

#[test]
fn a_page_has_room_for_so_many_messages_and_bytes() {
    let now = Instant::now();
    let mut queues = begun(now);
    for id in [1, 2] {
        queues.view_opened(view(id), now).expect("room");
    }
    for _ in 0..MAX_PAGE_MESSAGES {
        queues.message(message(1, 1), now).expect("room");
    }
    assert_eq!(queues.message(message(1, 1), now), Err(PageError::Full));
    for _ in 0..MAX_PAGE_LEN / MAX_PAGE_REQUEST_LEN {
        let largest = message(2, MAX_PAGE_REQUEST_LEN);
        queues.message(largest, now).expect("room");
    }
    assert_eq!(queues.message(message(2, 1), now), Err(PageError::Full));
    let too_long = message(2, MAX_PAGE_REQUEST_LEN + 1);
    assert_eq!(queues.message(too_long, now), Err(PageError::TooLong));
    assert_eq!(queues.message(message(3, 1), now), Err(PageError::Closed));
    // As much again once the plugin took it.
    told(&mut queues, now);
    for _ in 0..MAX_PAGE_LEN / MAX_PAGE_REQUEST_LEN {
        let largest = message(1, MAX_PAGE_REQUEST_LEN);
        queues.message(largest, now).expect("room again");
    }
    assert_eq!(queues.message(message(1, 1), now), Err(PageError::Full));
}

/// Whoever gave them counts them until then.
#[test]
fn the_bytes_of_a_message_go_when_it_is_taken_or_never_will_be() {
    static THERE: AtomicUsize = AtomicUsize::new(0);
    struct Counted(Vec<u8>);
    impl AsRef<[u8]> for Counted {
        fn as_ref(&self) -> &[u8] {
            &self.0
        }
    }
    impl Drop for Counted {
        fn drop(&mut self) {
            THERE.fetch_sub(self.0.len(), Ordering::SeqCst);
        }
    }
    let there = || THERE.load(Ordering::SeqCst);
    let now = Instant::now();
    let mut queues = begun(now);
    queues.view_opened(view(1), now).expect("room");
    for len in [1, 10, 100] {
        THERE.fetch_add(len, Ordering::SeqCst);
        let data = Bytes::from_owner(Counted(vec![0; len]));
        queues
            .message(
                Sent {
                    data,
                    ..message(1, 0)
                },
                now,
            )
            .expect("room");
    }
    assert_eq!(told(&mut queues, now)[..2], ["opened-1", "message-1"]);
    assert_eq!(there(), 0, "all were taken");

    THERE.fetch_add(1000, Ordering::SeqCst);
    let data = Bytes::from_owner(Counted(vec![0; 1000]));
    queues
        .message(
            Sent {
                data,
                ..message(1, 0)
            },
            now,
        )
        .expect("room");
    queues.view_closed(1, now);
    assert_eq!(there(), 1000, "it is still for the plugin");
    drop(queues);
    assert_eq!(there(), 0, "the run is over");
}

#[test]
fn a_message_is_paid_back_only_when_it_is_taken_and_the_page_is_open() {
    let now = Instant::now();
    let mut queues = begun(now);
    queues.view_opened(view(1), now).expect("room");
    queues.message(message(1, 10), now).expect("room");
    queues.message(message(1, 20), now).expect("room");
    let credits: Vec<_> = (0..2).map(|_| queues.take(now).expect("one").1).collect();
    assert_eq!(credits, [None, Some(Credit { view: 1, bytes: 10 })]);
    queues.view_closed(1, now);
    let (event, credit) = queues.take(now).expect("the other");
    assert_eq!((word(&event).as_str(), credit), ("message-1", None));
    assert_eq!(told(&mut queues, now), ["closed-1"]);
}

#[test]
fn a_full_queue_refuses_what_can_be_refused_and_keeps_the_last_state_of_the_rest() {
    let now = Instant::now();
    let mut queues = begun(now);
    queues.view_opened(view(1), now).expect("room");
    let _ = told(&mut queues, now);
    for id in 0..MAX_EVENTS as u64 {
        queues.command(command(id), now).expect("room");
    }
    assert_eq!(queues.command(command(0), now), Err(Busy));
    assert_eq!(queues.view_opened(view(2), now), Err(Busy));
    for _ in 0..1000 {
        queues.passed(joined(5), now);
        queues.passed(left(5), now);
        queues.passed(left(6), now);
        queues.passed(joined(6), now);
    }
    queues.passed(joined(7), now);
    queues.view_closed(1, now);
    assert_eq!(queues.late.len(), 4, "{:?}", queues.late);
    let chat = ChatMessage {
        id: 1,
        channel: 1,
        author: member(1),
        text: String::new(),
    };
    queues.chat_message(chat.clone(), now);
    queues.chat_message(chat, now);
    assert_eq!(queues.chat_left_out(), None);
    // What decides over an activity always finds room.
    let started = queues.activity_started(activity(9), now);
    assert_eq!(started, Ok(()));
    let events = told(&mut queues, now);
    let rest: Vec<_> = events
        .iter()
        .filter(|word| !word.starts_with("command"))
        .collect();
    assert_eq!(events.len() - rest.len(), MAX_EVENTS);
    for word in ["left-5", "joined-6", "joined-7", "closed-1", "started-9"] {
        let count = rest.iter().filter(|other| **other == word).count();
        assert_eq!(count, 1, "{word} in {rest:?}");
    }
    assert_eq!(rest.len(), 5, "{rest:?}");
    assert_eq!(queues.chat_left_out(), Some(2));
    assert_eq!(queues.chat_left_out(), None);
}

/// It would believe in people it was never told the end of.
#[test]
fn when_too_many_came_and_went_the_plugin_is_told_to_ask_who_is_there() {
    let now = Instant::now();
    let mut queues = begun(now);
    queues.view_opened(view(1), now).expect("room");
    let _ = told(&mut queues, now);
    for id in 0..MAX_EVENTS as u64 {
        queues.command(command(id), now).expect("room");
    }
    queues.view_closed(1, now);
    let people = MAX_LATE_PEOPLE as u64;
    for id in 0..people {
        queues.passed(joined(id), now);
        queues.passed(left(id), now);
    }
    let late_people = |queues: &Queues| {
        let late = queues.late.iter();
        late.filter(|late| is_presence(&late.event)).count()
    };
    assert_eq!(late_people(&queues), MAX_LATE_PEOPLE, "each once");
    assert!(!queues.events.contains(&Event::Configured));
    queues.passed(joined(people), now);
    assert_eq!(late_people(&queues), 0, "none of them is remembered");
    // Whoever comes after that may come after the plugin has asked.
    queues.passed(joined(7), now);
    let events = told(&mut queues, now);
    // The page is none of them, and nobody would ask for its end.
    assert_eq!(events[MAX_EVENTS..], ["closed-1", "configured", "joined-7"]);
    assert!(queues.pages.is_empty());
}

/// The plugin may know its number already: from the answer to its own start, or
/// from a command that waits. It would believe in it for ever.
#[test]
fn an_activity_that_ended_unheard_is_told_with_its_start_and_its_end() {
    let now = Instant::now();
    let mut queues = begun(now);
    let mut named = command(7);
    named.activity = Some(1);
    queues.command(named, now).expect("room");
    queues.activity_started(activity(1), now).expect("room");
    queues.view_opened(view(4), now).expect("room");
    queues.message(message(4, 1), now).expect("room");
    queues.view_closed(4, now);
    queues.activity_started(activity(2), now).expect("room");
    queues.activity_ended(1, now);
    let events = told(&mut queues, now);
    assert_eq!(
        events,
        [
            "command-7",
            "started-1",
            "opened-4",
            "message-4",
            "closed-4",
            "started-2",
            "ended-1"
        ]
    );
    assert_eq!((queues.ordinary, queues.pages.len()), (0, 0));
}

#[test]
fn so_many_ends_of_activities_wait_and_then_none_begins() {
    let now = Instant::now();
    let mut queues = begun(now);
    let most = MAX_ENDS_UNHEARD as u64;
    for id in 0..most {
        queues.activity_started(activity(id), now).expect("room");
        queues.activity_ended(id, now);
    }
    for _ in 0..1000 {
        assert_eq!(queues.activity_started(activity(most), now), Err(Busy));
    }
    assert_eq!(queues.events.len(), 2 * MAX_ENDS_UNHEARD);
    // The start of the first makes no room, its end does.
    let _ = queues.take(now);
    assert_eq!(queues.activity_started(activity(most), now), Err(Busy));
    let _ = queues.take(now);
    assert_eq!(queues.activity_started(activity(most), now), Ok(()));
    let events = told(&mut queues, now);
    let ends = events.iter().filter(|word| word.starts_with("ended"));
    assert_eq!(ends.count(), MAX_ENDS_UNHEARD - 1);
    assert_eq!(events.last().map(String::as_str), Some("started-64"));
}

#[test]
fn changed_settings_are_told_once() {
    let now = Instant::now();
    let mut queues = begun(now);
    for _ in 0..1000 {
        queues.configured(now);
    }
    assert_eq!(told(&mut queues, now), ["configured"]);
    queues.configured(now);
    assert_eq!(told(&mut queues, now), ["configured"]);
}

#[test]
fn stopping_comes_before_what_waits_and_nothing_comes_behind_it() {
    let now = Instant::now();
    let mut queues = begun(now);
    queues.command(command(1), now).expect("room");
    queues.stop(now);
    assert_eq!(told(&mut queues, now), ["stopping"]);
    assert!(queues.is_over());
    let started = queues.activity_started(activity(1), now);
    assert_eq!(started, Ok(()), "nobody has to know that it is over");
    assert_eq!(told(&mut queues, now), Vec::<String>::new());
    assert!(!queues.waits());
}

#[test]
fn a_plugin_hangs_that_takes_nothing_while_something_waits() {
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    let mut queues = begun(start);
    assert_eq!(queues.hangs_at(HANGING), None);
    queues.command(command(1), at(100)).expect("room");
    queues.command(command(2), at(110)).expect("room");
    assert_eq!(queues.hangs_at(HANGING), Some(at(130)));
    // Whoever takes one has the time once more.
    let _ = queues.take(at(120));
    assert_eq!(queues.hangs_at(HANGING), Some(at(150)));
    let _ = queues.take(at(121));
    assert_eq!(queues.hangs_at(HANGING), None);
}

#[test]
fn so_many_pages_are_open_at_a_time() {
    let now = Instant::now();
    let mut queues = begun(now);
    for id in 0..MAX_VIEWS as u64 {
        queues.view_opened(view(id), now).expect("room");
    }
    let more = MAX_VIEWS as u64;
    assert_eq!(queues.view_opened(view(more), now), Err(Busy));
    let _ = told(&mut queues, now);
    queues.view_closed(1, now);
    // A page counts until the plugin knows it is closed.
    assert_eq!(queues.view_opened(view(more), now), Err(Busy));
    let _ = told(&mut queues, now);
    queues.view_opened(view(more), now).expect("room");
}
