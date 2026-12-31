//! The pictures of a page: which come, when they are asked for, and what is
//! passed over.

use parties_proto::limits::MAX_PAGE_PICTURE_NAME;

use super::*;
use crate::page::ArrivedPicture;

#[tokio::test(start_paused = true)]
async fn a_picture_is_put_together_as_it_is_read_and_given_out_whole() {
    let desk = desk();
    let stream = open(&desk);
    desk.ask_picture("card").expect("asked");
    assert_eq!(asked(&desk, stream), ["card"]);
    let len = 2 * PAGE_PICTURE_PART_LEN + 1;
    for (name, data) in [
        ("card", PAGE_PICTURE_PART_LEN),
        ("", PAGE_PICTURE_PART_LEN),
        ("", 1),
    ] {
        assert_eq!(desk.part(stream, &part(name, len, data)), Ok(()));
        say(&desk, stream, 3).expect("room");
    }
    desk.part(stream, &part("card", 0, 0))
        .expect("it is gone now");
    let mut events = Vec::new();
    while let Some(event) = event(&desk) {
        events.push(event);
    }
    // A message is not held up by a picture that is not whole.
    let text = PageEvent::Message(vec![1; 3].into());
    let whole = |file: Option<Bytes>| {
        let name = "card".to_owned();
        PageEvent::Picture(ArrivedPicture { name, file })
    };
    let picture = whole(Some(vec![2; len].into()));
    let wanted = [text.clone(), text.clone(), picture, text, whole(None)];
    assert_eq!(events, wanted);
}

#[tokio::test(start_paused = true)]
async fn parts_of_pictures_have_a_window_and_names_of_their_own() {
    let desk = desk();
    let stream = open(&desk);
    let one = part("card", 9 * PAGE_PICTURE_PART_LEN, PAGE_PICTURE_PART_LEN);
    let fit = PAGE_PICTURE_WINDOW / cost(PAGE_PICTURE_PART_LEN);
    for _ in 0..fit {
        assert_eq!(desk.part(stream, &one), Ok(()));
    }
    assert_eq!(desk.part(stream, &one), Err(PageError::NoRoom));
    // A message goes before the next part.
    assert_eq!(say(&desk, stream, MAX_PAGE_MESSAGE_LEN), Ok(()));

    let mut long = part("", 20_000, PAGE_PICTURE_PART_LEN + 1);
    assert_eq!(desk.part(stream, &long), Err(PageError::PictureParts));
    long = part(&"x".repeat(MAX_PAGE_PICTURE_NAME + 1), 1, 1);
    assert_eq!(desk.part(stream, &long), Err(PageError::PictureName));
}

/// The parts lie: the reader finds out, and the page is over.
#[tokio::test(start_paused = true)]
async fn parts_that_make_no_picture_end_the_page() {
    for liar in [part("", 5, 5), part("card", 4, 5), part("card", 5, 0)] {
        let desk = desk();
        let stream = open(&desk);
        // That it opened is news for the session, and so is its end.
        soon(desk.to_session.notified()).await;
        desk.part(stream, &liar).expect("it is no longer than any");
        say(&desk, stream, 3).expect("room");
        assert_eq!(desk.to_write(stream), ToWrite::Nothing(None));
        let over = PageEvent::Over(PageOver::ServerFault);
        assert_eq!(desk.next().await, Some(over));
        assert_eq!(desk.next().await, None);
        // The stream is told, whatever it does at the moment, and the session.
        desk.closed().await;
        soon(desk.to_session.notified()).await;
        assert_eq!(desk.to_write(stream), ToWrite::End);
        assert_eq!(say(&desk, stream, 3), Ok(()));
        assert!(desk.plain().lane.arrived.is_empty());
    }
}

fn names(count: usize) -> Vec<String> {
    (0..count).map(|index| format!("card {index}")).collect()
}

/// The names the stream asks the server for now.
fn asked(desk: &Desk, stream: u64) -> Vec<String> {
    let name = |kind| match kind {
        ToServer::Picture(name) => name,
        other => panic!("a picture is asked for, and not {other:?}"),
    };
    written(desk, stream).into_iter().map(name).collect()
}

/// A page wants as many as it likes. The server is asked for them at its pace,
/// and the page does nothing for it.
#[tokio::test(start_paused = true)]
async fn so_many_pictures_are_asked_for_at_once_and_in_a_second() {
    let desk = desk();
    let stream = open(&desk);
    assert_eq!(desk.ask_picture(""), Err(NotSent::PictureName));
    let wanted = names(MAX_PAGE_PICTURES);
    for name in &wanted {
        assert_eq!(desk.ask_picture(name), Ok(()));
    }
    assert_eq!(asked(&desk, stream), wanted);
    for name in &wanted[..2] {
        assert_eq!(desk.ask_picture(name), Ok(()));
    }
    let begin = Instant::now();
    for name in &wanted[..2] {
        let ToWrite::Nothing(Some(at)) = desk.to_write(stream) else {
            panic!("it is too early for {name}");
        };
        // A message does not wait for that.
        desk.send(b"now").expect("sent");
        let now = ToServer::Message(Bytes::from_static(b"now"));
        assert_eq!(desk.to_write(stream), ToWrite::Frame(now));
        desk.taken(stream, took(1, 3)).expect("it was sent");
        // That it was sent was said, and then only the time does.
        for _ in 0..2 {
            let writes = desk.writes(Some(at));
            let writes = tokio::time::timeout(Duration::from_secs(1), writes);
            writes.await.expect("the time comes");
        }
        assert_eq!(asked(&desk, stream), [name.as_str()]);
    }
    assert_eq!(begin.elapsed(), Duration::from_millis(50));
    assert_eq!(desk.to_write(stream), ToWrite::Nothing(None));
}

/// The server counts for each stream, and so does the client: whoever shows the
/// page asks for all of its pictures again without waiting.
#[tokio::test(start_paused = true)]
async fn a_page_that_begins_anew_asks_for_all_its_pictures_at_once() {
    let desk = desk();
    let wanted = names(MAX_PAGE_PICTURES);
    for _ in 0..3 {
        let stream = open(&desk);
        for name in &wanted {
            assert_eq!(desk.ask_picture(name), Ok(()));
        }
        assert_eq!(asked(&desk, stream), wanted);
    }
}

/// The names of the pictures the reader gets.
fn pictures(desk: &Desk) -> Vec<String> {
    let mut names = Vec::new();
    while let Some(event) = event(desk) {
        match event {
            PageEvent::Picture(picture) => names.push(picture.name),
            other => panic!("a picture, and not {other:?}"),
        }
    }
    names
}

/// What the page did not ask for on this stream it does not get, however much
/// of it comes. The server may send as much more all the same, or one that
/// was forgotten on its way would hold up the page.
#[tokio::test(start_paused = true)]
async fn a_picture_nobody_asked_for_is_passed_over_and_credited() {
    let desk = desk();
    open(&desk);
    desk.ask_picture("before").expect("asked");
    let stream = open(&desk);
    desk.ask_picture("card").expect("asked");
    assert_eq!(asked(&desk, stream), ["card"]);
    let mut credit = 0;
    for name in ["other", "before"].iter().cycle().take(500) {
        let one = part(name, PAGE_PICTURE_PART_LEN, PAGE_PICTURE_PART_LEN);
        assert_eq!(desk.part(stream, &one), Ok(()));
        assert_eq!(event(&desk), None);
        for kind in written(&desk, stream) {
            let ToServer::Taken(taken) = kind else {
                panic!("what was taken, and not {kind:?}");
            };
            credit += usize::try_from(taken).expect("short");
        }
    }
    assert_eq!(credit, 500 * cost(PAGE_PICTURE_PART_LEN));
    desk.part(stream, &part("card", 1, 1)).expect("room");
    assert_eq!(pictures(&desk), ["card"]);
    assert_eq!(desk.state(), PageState::Open);
}

/// The page remembers as many as the server, and the same.
#[tokio::test(start_paused = true)]
async fn one_picture_more_and_the_first_is_forgotten() {
    let desk = desk();
    let stream = open(&desk);
    let wanted = names(MAX_PAGE_PICTURES + 1);
    for name in &wanted[..MAX_PAGE_PICTURES] {
        desk.ask_picture(name).expect("asked");
    }
    // Asking again counts as asking last, and pushes out nobody.
    for again in [0, MAX_PAGE_PICTURES / 2] {
        desk.ask_picture(&wanted[again]).expect("asked");
    }
    let come = |names: &[String]| {
        for name in names {
            desk.part(stream, &part(name, 0, 0)).expect("room");
        }
        pictures(&desk)
    };
    assert_eq!(come(&wanted), wanted[..MAX_PAGE_PICTURES]);
    desk.ask_picture(&wanted[MAX_PAGE_PICTURES]).expect("asked");
    let mut left = wanted.clone();
    left.remove(1);
    assert_eq!(come(&wanted), left);
    // The server is not asked for one that was forgotten before its turn.
    let mut due = asked(&desk, stream);
    due.sort();
    left.sort();
    assert_eq!(due, left);
}
