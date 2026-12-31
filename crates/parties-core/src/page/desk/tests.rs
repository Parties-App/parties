//! What waits at a page, and every bound of it at the number and one beyond.

use parties_proto::limits::{
    MAX_PAGE_LEN, MAX_PAGE_MESSAGES, MAX_PAGE_PICTURES, PAGE_FRAME_OVERHEAD,
    PAGE_MESSAGES_A_SECOND, PAGE_MESSAGES_AT_ONCE, PAGE_TAKEN_AT_LEAST,
};
use proptest::prelude::*;
use tokio::time::{Duration, advance};

use super::*;

mod pictures;

fn messages() -> Arc<Mutex<Pace>> {
    let pace = Pace::new(PAGE_MESSAGES_A_SECOND, PAGE_MESSAGES_AT_ONCE);
    Arc::new(Mutex::new(pace))
}

fn desk() -> Desk {
    Desk::new(messages(), Arc::default())
}

/// A page that is open, whose reader knows it, and the number of its stream.
fn open(desk: &Desk) -> u64 {
    let stream = desk.ask();
    desk.opened(stream);
    assert_eq!(event(desk), Some(PageEvent::Began));
    stream
}

/// What is there already, or it never comes: the clock of these tests stands
/// still.
async fn soon(told: impl Future<Output = ()>) {
    let told = tokio::time::timeout(Duration::from_millis(1), told).await;
    told.expect("it was told");
}

/// The next event that is there already.
fn event(desk: &Desk) -> Option<PageEvent> {
    match desk.to_read() {
        ToRead::Event(event) => Some(event),
        ToRead::Nothing(_) | ToRead::End => None,
    }
}

fn say(desk: &Desk, stream: u64, len: usize) -> Result<(), PageError> {
    desk.message(stream, &Bytes::from(vec![1; len]))
}

fn part(name: &str, len: usize, data: usize) -> PagePicture {
    PagePicture {
        name: name.to_owned(),
        len: u32::try_from(len).expect("short"),
        data: vec![2; data].into(),
    }
}

/// Everything the stream would write now.
fn written(desk: &Desk, stream: u64) -> Vec<ToServer> {
    let mut written = Vec::new();
    while let ToWrite::Frame(kind) = desk.to_write(stream) {
        written.push(kind);
    }
    written
}

fn took(messages: usize, bytes: usize) -> PageCredit {
    PageCredit {
        messages: messages.try_into().expect("few"),
        bytes: bytes.try_into().expect("few"),
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_is_sent_before_the_reader_knows_that_the_page_began() {
    let desk = desk();
    assert_eq!(desk.send(b"early"), Err(NotSent::NotOpen));
    let stream = desk.ask();
    assert_eq!(desk.ask_picture("card"), Err(NotSent::NotOpen));
    desk.opened(stream);
    assert_eq!(desk.state(), PageState::Open);
    assert_eq!(desk.send(b"early"), Err(NotSent::NotOpen));
    assert_eq!(event(&desk), Some(PageEvent::Began));
    assert_eq!(desk.send(b"one"), Ok(()));
    assert_eq!(desk.send(b"two"), Ok(()));
    let texts = [b"one", b"two"].map(|text| ToServer::Message(Bytes::from_static(text)));
    assert_eq!(written(&desk, stream), texts);
}

#[tokio::test(start_paused = true)]
async fn a_message_has_so_many_bytes_and_no_more() {
    let desk = desk();
    let stream = open(&desk);
    let longest = vec![0; MAX_PAGE_REQUEST_LEN + 1];
    assert_eq!(desk.send(&longest), Err(NotSent::TooLong));
    assert_eq!(desk.send(&longest[1..]), Ok(()));
    assert_eq!(say(&desk, stream, MAX_PAGE_MESSAGE_LEN), Ok(()));
    let too_long = say(&desk, stream, MAX_PAGE_MESSAGE_LEN + 1);
    assert_eq!(too_long, Err(PageError::TooLong));
}

/// By number and by length: what has no room is refused, and the reader is told
/// once, when it would go.
#[tokio::test(start_paused = true)]
async fn more_than_the_plugin_took_is_refused_until_there_is_room() {
    let fits = MAX_PAGE_LEN / MAX_PAGE_REQUEST_LEN;
    for (len, fits) in [(1, MAX_PAGE_MESSAGES), (MAX_PAGE_REQUEST_LEN, fits)] {
        let desk = desk();
        let stream = open(&desk);
        let message = vec![0; len];
        for sent in 0..fits {
            assert_eq!(desk.send(&message), Ok(()), "{sent}");
        }
        assert_eq!(desk.send(&message), Err(NotSent::NoRoom));
        assert_eq!(event(&desk), None);
        assert_eq!(written(&desk, stream).len(), fits);
        // Written is not taken.
        assert_eq!(desk.send(&message), Err(NotSent::NoRoom));
        desk.taken(stream, took(1, len)).expect("it was sent");
        assert_eq!(event(&desk), Some(PageEvent::Room));
        assert_eq!(event(&desk), None);
        assert_eq!(desk.send(&message), Ok(()));
        assert_eq!(desk.send(&message), Err(NotSent::NoRoom));
        // Nobody takes more than there is.
        let all = desk.taken(stream, took(fits + 1, len));
        assert_eq!(all, Err(PageError::NotSent));
    }
}

/// Two pages of one session have one pace, and a new stream has no other.
#[tokio::test(start_paused = true)]
async fn all_pages_together_say_so_much_in_a_second() {
    let messages = messages();
    let desks = [0, 1].map(|_| Desk::new(Arc::clone(&messages), Arc::default()));
    let streams = desks.each_ref().map(open);
    let half = PAGE_MESSAGES_AT_ONCE / 2;
    for desk in &desks {
        for _ in 0..half {
            assert_eq!(desk.send(b"x"), Ok(()));
        }
    }
    let [first, second] = &desks;
    assert_eq!(first.send(b"x"), Err(NotSent::TooOften));
    assert_eq!(second.send(b"x"), Err(NotSent::TooOften));
    // It is told when the time has come, without anything else happening.
    let begin = Instant::now();
    assert_eq!(first.next().await, Some(PageEvent::Room));
    assert_eq!(begin.elapsed(), Duration::from_millis(25));
    assert_eq!(first.send(b"x"), Ok(()));

    first.taken(streams[0], took(1, 1)).expect("it was sent");
    open(first);
    assert_eq!(first.send(b"x"), Err(NotSent::TooOften));
}

#[tokio::test(start_paused = true)]
async fn what_came_waits_within_the_window_and_what_was_read_makes_room() {
    let desk = desk();
    let stream = open(&desk);
    // Four that fill the window to the byte.
    let len = PAGE_WINDOW / 4 - PAGE_FRAME_OVERHEAD;
    for _ in 0..4 {
        assert_eq!(say(&desk, stream, len), Ok(()));
    }
    assert_eq!(say(&desk, stream, 0), Err(PageError::NoRoom));
    // That it arrived is not said: nobody has read it.
    assert_eq!(written(&desk, stream), []);
    let read = event(&desk);
    assert!(matches!(read, Some(PageEvent::Message(message)) if message.len() == len));
    let credit = u32::try_from(cost(len)).expect("short");
    assert_eq!(written(&desk, stream), [ToServer::Taken(credit)]);
    assert_eq!(say(&desk, stream, len), Ok(()));
    assert_eq!(say(&desk, stream, 0), Err(PageError::NoRoom));
}

#[tokio::test(start_paused = true)]
async fn what_was_taken_is_said_once_it_is_enough_and_in_one() {
    let desk = desk();
    let stream = open(&desk);
    let small = PAGE_TAKEN_AT_LEAST / 4 - PAGE_FRAME_OVERHEAD;
    for read in 1..=8 {
        say(&desk, stream, small).expect("room");
        assert!(event(&desk).is_some());
        if read < 4 {
            assert_eq!(written(&desk, stream), [], "{read}");
        }
    }
    // Twice so much was taken before the stream could write.
    let credit = u32::try_from(2 * PAGE_TAKEN_AT_LEAST).expect("short");
    assert_eq!(written(&desk, stream), [ToServer::Taken(credit)]);
}

/// What was read from the stream is one piece of memory for many frames, and is
/// not kept for one of them.
#[tokio::test(start_paused = true)]
async fn what_waits_is_no_piece_of_what_was_read() {
    let desk = desk();
    let stream = open(&desk);
    let read = Bytes::from(vec![7; 100]);
    desk.message(stream, &read.slice(10..13)).expect("room");
    let data = read.slice(20..23);
    let one = PagePicture {
        data,
        ..part("card", 3, 0)
    };
    desk.part(stream, &one).expect("room");
    let plain = desk.plain();
    assert_eq!(plain.lane.arrived.len(), 2);
    for arrived in &plain.lane.arrived {
        let kept = match arrived {
            Arrived::Message(message) => message,
            Arrived::Part(part) => &part.data,
        };
        assert_eq!(kept.as_ref(), [7; 3]);
        assert!(!read.as_ptr_range().contains(&kept.as_ptr()));
    }
}

/// How long it was open is known until it is asked for again.
#[tokio::test(start_paused = true)]
async fn a_page_knows_how_long_its_stream_was_open() {
    let desk = desk();
    let stream = desk.ask();
    advance(Duration::from_secs(5)).await;
    assert_eq!(desk.lasted(), None);
    desk.opened(stream);
    advance(Duration::from_secs(7)).await;
    assert_eq!(desk.lasted(), Some(Duration::from_secs(7)));
    desk.wait();
    assert_eq!(desk.lasted(), None);
}

/// A page that begins anew has nothing of what was before, and hears nothing
/// from the stream it had.
#[tokio::test(start_paused = true)]
async fn a_new_stream_begins_with_nothing() {
    let desk = desk();
    let old = open(&desk);
    desk.send(b"old").expect("sent");
    desk.ask_picture("old").expect("asked");
    say(&desk, old, 3).expect("room");
    say(&desk, old, 4).expect("room");
    let new = desk.ask();
    assert_eq!(desk.state(), PageState::Opening);
    // What was there is still read until the new one opens.
    let read = Some(PageEvent::Message(vec![1; 3].into()));
    assert_eq!(event(&desk), read);
    assert_eq!(say(&desk, old, 5), Ok(()));
    desk.opened(old);
    assert_eq!(desk.state(), PageState::Opening);
    assert_eq!(desk.to_write(old), ToWrite::End);
    desk.opened(new);
    assert_eq!(event(&desk), Some(PageEvent::Began));
    assert_eq!(event(&desk), None);
    assert_eq!(written(&desk, new), []);
    desk.wait();
    assert_eq!(desk.state(), PageState::Waiting);
    desk.opened(new);
    assert_eq!(desk.state(), PageState::Waiting);
}

#[tokio::test(start_paused = true)]
async fn a_page_that_is_over_is_read_to_its_end_and_says_why_once() {
    let desk = desk();
    let stream = open(&desk);
    desk.send(b"last").expect("sent");
    desk.ask_picture("late").expect("asked");
    say(&desk, stream, 3).expect("room");
    desk.over(PageOver::Ended);
    desk.over(PageOver::Left);
    assert_eq!(desk.state(), PageState::Over(PageOver::Ended));
    assert_eq!(desk.send(b"late"), Err(NotSent::NotOpen));
    // What comes now is for nobody.
    assert_eq!(say(&desk, stream, 5), Ok(()));
    let message = ToServer::Message(Bytes::from_static(b"last"));
    assert_eq!(written(&desk, stream), [message]);
    assert_eq!(desk.to_write(stream), ToWrite::End);
    desk.closed().await;
    let heard = PageEvent::Message(vec![1; 3].into());
    assert_eq!(desk.next().await, Some(heard));
    let over = PageEvent::Over(PageOver::Ended);
    assert_eq!(desk.next().await, Some(over));
    assert_eq!(desk.next().await, None);
    assert_eq!(desk.next().await, None);
}

/// Nobody reads it any more: what waits for a reader goes at once, and what was
/// said to the plugin still goes there.
#[tokio::test(start_paused = true)]
async fn a_page_that_was_closed_keeps_only_what_it_said() {
    let desk = desk();
    let stream = open(&desk);
    soon(desk.to_session.notified()).await;
    desk.send(b"last").expect("sent");
    say(&desk, stream, 3).expect("room");
    // Half of a picture is there.
    desk.ask_picture("card").expect("asked");
    assert_eq!(written(&desk, stream).len(), 2);
    desk.send(b"last").expect("sent");
    desk.part(stream, &part("card", 2, 1)).expect("room");
    desk.close();
    soon(desk.to_session.notified()).await;
    assert_eq!(desk.plain().lane.pictures.len(), 0);
    assert_eq!(desk.state(), PageState::Over(PageOver::Closed));
    assert_eq!(desk.plain().lane.arrived.capacity(), 0);
    let message = ToServer::Message(Bytes::from_static(b"last"));
    assert_eq!(written(&desk, stream), [message]);
    assert_eq!(desk.to_write(stream), ToWrite::End);
}

/// It may be dropped while the session loses its connection or asks for the
/// page again. It would take the place of another for good.
#[test]
fn a_page_that_was_closed_stays_closed_whatever_the_session_does() {
    let desk = desk();
    let stream = open(&desk);
    desk.send(b"last").expect("sent");
    desk.close();
    desk.ask();
    assert_eq!(desk.state(), PageState::Over(PageOver::Closed));
    desk.wait();
    assert_eq!(desk.state(), PageState::Over(PageOver::Closed));
    // Its stream is still the one that writes what was said.
    assert_eq!(written(&desk, stream).len(), 1);
}

#[derive(Clone, Debug)]
enum Step {
    Message(usize),
    Part(String, usize, usize),
    Taken(u32, u32),
    Read,
    Write,
    Send(usize),
    Ask(u8),
    Begin,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (0..=MAX_PAGE_MESSAGE_LEN + 1).prop_map(Step::Message),
        (0..100_usize).prop_map(Step::Message),
        (
            "[a-z]{0,3}",
            0..3 * PAGE_PICTURE_PART_LEN,
            0..=PAGE_PICTURE_PART_LEN + 1
        )
            .prop_map(|(name, len, data)| Step::Part(name, len, data)),
        (0..4_u32, 0..40_000_u32).prop_map(|(messages, bytes)| Step::Taken(messages, bytes)),
        Just(Step::Read),
        Just(Step::Write),
        (0..=MAX_PAGE_REQUEST_LEN + 1).prop_map(Step::Send),
        any::<u8>().prop_map(Step::Ask),
        Just(Step::Begin),
    ]
}

proptest! {
    /// Whatever a server sends and whatever the reader does, what waits stays
    /// within its bounds, and nothing panics.
    #[test]
    fn whatever_comes_what_waits_is_bounded(steps in prop::collection::vec(step(), 1..300)) {
        let desk = desk();
        let mut stream = open(&desk);
        for step in steps {
            // What an error means is the stream's to say. Here it goes on.
            match step {
                Step::Message(len) => drop(say(&desk, stream, len)),
                Step::Part(name, len, data) => drop(desk.part(stream, &part(&name, len, data))),
                Step::Taken(messages, bytes) => drop(desk.taken(stream, PageCredit { messages, bytes })),
                Step::Read => drop(event(&desk)),
                Step::Write => drop(desk.to_write(stream)),
                Step::Send(len) => drop(desk.send(&vec![0; len])),
                Step::Ask(card) => drop(desk.ask_picture(&format!("{card}"))),
                Step::Begin => {
                    stream = desk.ask();
                    desk.opened(stream);
                }
            }
            let plain = desk.plain();
            let lane = &plain.lane;
            let arrived = lane.arrived.iter().map(|arrived| match arrived {
                Arrived::Message(message) => cost(message.len()),
                Arrived::Part(part) => cost(part.data.len()),
            });
            prop_assert!(arrived.sum::<usize>() <= PAGE_WINDOW);
            prop_assert!(lane.messages.len() <= MAX_PAGE_MESSAGES);
            prop_assert!(lane.messages.iter().map(Bytes::len).sum::<usize>() <= MAX_PAGE_LEN);
            prop_assert!(lane.pictures.len() <= MAX_PAGE_PICTURES);
        }
    }
}
