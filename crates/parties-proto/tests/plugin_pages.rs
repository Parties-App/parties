//! The stream of an open page (`docs/architecture/21-plugins.md` section 6):
//! its bytes, what it may hold, and how much each side sends before the other
//! has taken it.

mod common;

use bytes::{Bytes, BytesMut};
use common::hex;
use parties_proto::frame::FrameCodec;
use parties_proto::limits::{
    MAX_LANGUAGE_LEN, MAX_PAGE_LEN, MAX_PAGE_MESSAGE_LEN, MAX_PAGE_MESSAGES, MAX_PAGE_PICTURE_LEN,
    MAX_PAGE_PICTURE_NAME, MAX_PAGE_PICTURE_SIDE, MAX_PAGE_REQUEST_LEN, PAGE_PICTURE_PART_LEN,
    PAGE_PICTURE_WINDOW, PAGE_TAKEN_AT_LEAST, PAGE_WINDOW,
};
use parties_proto::plugins::page::{
    ArrivedPicture, PageError, PictureParts, Took, UnderWay, Untaken, check_open,
    check_picture_name, cost, is_picture,
};
use parties_proto::prost::Message as _;
use parties_proto::v2::{
    OpenPage, PageClientFrame, PageCredit, PageEnd, PageEndReason, PagePicture, PageServerFrame,
    page_client_frame, page_server_frame,
};
use proptest::prelude::*;

fn from_client(kind: page_client_frame::Kind) -> PageClientFrame {
    PageClientFrame { kind: Some(kind) }
}

fn from_server(kind: page_server_frame::Kind) -> PageServerFrame {
    PageServerFrame { kind: Some(kind) }
}

#[test]
fn the_frames_have_these_bytes() {
    use page_client_frame::Kind;
    let open = OpenPage {
        activity_id: 300,
        language: "en".to_owned(),
    };
    for (kind, bytes) in [
        (Kind::Open(open), "0a 07 08 ac 02 12 02 65 6e"),
        (Kind::Message(Bytes::from_static(b"hi")), "12 02 68 69"),
        (Kind::Taken(300), "18 ac 02"),
        (Kind::Picture("a".to_owned()), "22 01 61"),
    ] {
        assert_eq!(from_client(kind).encode_to_vec(), hex(bytes));
    }
    use page_server_frame::Kind as Said;
    let credit = PageCredit {
        messages: 2,
        bytes: 3,
    };
    let picture = PagePicture {
        name: "a".to_owned(),
        len: 2,
        data: Bytes::from_static(b"hi"),
    };
    let end = PageEnd {
        reason: PageEndReason::Restarted.into(),
        retry_after_ms: 5,
    };
    for (kind, bytes) in [
        (Said::PartyTimeMs(300), "08 ac 02"),
        (Said::Message(Bytes::from_static(b"hi")), "12 02 68 69"),
        (Said::Taken(credit), "1a 04 08 02 10 03"),
        (Said::Picture(picture), "22 09 0a 01 61 10 02 1a 02 68 69"),
        (Said::End(end), "2a 04 08 06 10 05"),
    ] {
        assert_eq!(from_server(kind).encode_to_vec(), hex(bytes));
    }
}

/// Sections 4.1, 4.3 and 6 name these.
#[test]
fn the_bounds_are_those_of_the_document() {
    use parties_proto::limits;
    const KIB: usize = 1024;
    assert_eq!(MAX_PAGE_REQUEST_LEN, 16 * KIB);
    assert_eq!((MAX_PAGE_MESSAGES, MAX_PAGE_LEN), (64, 256 * KIB));
    assert_eq!(limits::PAGE_MESSAGES_A_SECOND, 40);
    assert_eq!(limits::PAGE_MESSAGES_AT_ONCE, 80);
    assert_eq!(MAX_PAGE_MESSAGE_LEN, 64 * KIB);
    assert_eq!(limits::PAGE_FRAME_OVERHEAD, 64);
    assert_eq!((PAGE_WINDOW, PAGE_TAKEN_AT_LEAST), (256 * KIB, 32 * KIB));
    assert_eq!(
        (PAGE_PICTURE_PART_LEN, PAGE_PICTURE_WINDOW),
        (16 * KIB, 65_792)
    );
    assert_eq!(MAX_PAGE_PICTURE_LEN, 512 * KIB);
    assert_eq!(limits::MAX_PAGE_PICTURES, 64);
    assert_eq!(limits::PAGE_PICTURES_ASKED_A_SECOND, 40);
    assert_eq!(limits::PAGE_FRAMES_A_SECOND, 50);
    assert_eq!(limits::PAGE_FRAMES_AT_ONCE, 200);
    assert_eq!(limits::PAGE_TIME_EVERY.as_secs(), 30);
}

#[test]
fn the_longest_of_each_fits_a_frame_and_not_much_more_does() {
    let whole = |codec: FrameCodec, message: &dyn Fn(usize) -> Vec<u8>, most: usize| {
        let mut stream = BytesMut::new();
        assert_eq!(codec.encode_bytes(&message(most), &mut stream), Ok(()));
        let longer = codec.encode_bytes(&message(most + 1024), &mut stream);
        assert!(longer.is_err());
    };
    let message = |len| {
        let data = Bytes::from(vec![1; len]);
        from_client(page_client_frame::Kind::Message(data)).encode_to_vec()
    };
    whole(FrameCodec::PAGE_TO_SERVER, &message, MAX_PAGE_REQUEST_LEN);
    let message = |len| {
        let data = Bytes::from(vec![1; len]);
        from_server(page_server_frame::Kind::Message(data)).encode_to_vec()
    };
    whole(FrameCodec::PAGE_TO_CLIENT, &message, MAX_PAGE_MESSAGE_LEN);

    let name = "\u{1F0A1}".repeat(MAX_PAGE_PICTURE_NAME);
    let asks = from_client(page_client_frame::Kind::Picture(name.clone()));
    assert!(asks.encoded_len() <= FrameCodec::PAGE_TO_SERVER.max_len());
    let part = PagePicture {
        name,
        len: u32::MAX,
        data: Bytes::from(vec![1; PAGE_PICTURE_PART_LEN]),
    };
    let part = from_server(page_server_frame::Kind::Picture(part));
    assert!(part.encoded_len() <= FrameCodec::PAGE_TO_CLIENT.max_len());
}

#[test]
fn a_language_is_a_tag_and_a_picture_has_a_name() {
    let open = |language: &str| {
        check_open(&OpenPage {
            activity_id: 1,
            language: language.to_owned(),
        })
    };
    for tag in ["en", "pt-BR", "sr-Latn", &"x".repeat(MAX_LANGUAGE_LEN)] {
        assert_eq!(open(tag), Ok(()), "{tag}");
    }
    let long = "x".repeat(MAX_LANGUAGE_LEN + 1);
    for tag in ["", "en_US", "en US", "\u{e9}", &long] {
        assert_eq!(open(tag), Err(PageError::Language), "{tag}");
    }
    // Counted in characters.
    let longest = "\u{1F0A1}".repeat(MAX_PAGE_PICTURE_NAME);
    assert_eq!(check_picture_name("cover"), Ok(()));
    assert_eq!(check_picture_name(&longest), Ok(()));
    let long = "x".repeat(MAX_PAGE_PICTURE_NAME + 1);
    for name in ["", &long, "a\nb", "a\0b", "a\u{202e}b", "a\u{200d}b"] {
        assert_eq!(check_picture_name(name), Err(PageError::PictureName));
    }
}

/// As much of a PNG as says how large it is.
fn png(width: u32, height: u32, len: usize) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend_from_slice(&width.to_be_bytes());
    data.extend_from_slice(&height.to_be_bytes());
    data.extend_from_slice(&[8, 6, 0, 0, 0]);
    data.resize(len.max(data.len()), 0);
    data
}

#[test]
fn a_picture_says_that_it_is_not_too_large() {
    let side = MAX_PAGE_PICTURE_SIDE;
    assert!(is_picture(&png(side, side, MAX_PAGE_PICTURE_LEN)));
    assert!(is_picture(&png(1, side, 0)));
    for wrong in [
        png(side, side, MAX_PAGE_PICTURE_LEN + 1),
        png(side + 1, 1, 0),
        png(1, side + 1, 0),
        png(0, 1, 0),
        b"no picture at all".to_vec(),
        Vec::new(),
    ] {
        assert!(!is_picture(&wrong));
    }
}

fn credit(messages: u32, bytes: u32) -> PageCredit {
    PageCredit { messages, bytes }
}

#[test]
fn a_page_sends_so_many_messages_and_so_many_bytes_before_they_are_taken() {
    let mut few = Untaken::default();
    for _ in 0..MAX_PAGE_LEN / MAX_PAGE_REQUEST_LEN {
        assert_eq!(few.send(MAX_PAGE_REQUEST_LEN), Ok(()));
    }
    assert_eq!(few.send(1), Err(PageError::NoRoom));
    assert_eq!(few.take(credit(1, 1)), Ok(()));
    assert_eq!(few.send(1), Ok(()));

    let mut many = Untaken::default();
    for _ in 0..MAX_PAGE_MESSAGES {
        assert_eq!(many.send(0), Ok(()));
    }
    assert_eq!(many.send(0), Err(PageError::NoRoom));
    assert_eq!(many.take(credit(1, 0)), Ok(()));
    assert_eq!(many.send(0), Ok(()));

    let mut long = Untaken::default();
    let too_long = MAX_PAGE_REQUEST_LEN + 1;
    assert_eq!(long.send(too_long), Err(PageError::TooLong));
    assert_eq!(long, Untaken::default());
}

/// To the byte: a server and a client that count differently by one would call
/// each other broken.
#[test]
fn there_is_room_up_to_the_very_bound() {
    let mut untaken = Untaken::default();
    assert!(untaken.has_room(MAX_PAGE_REQUEST_LEN));
    assert!(!untaken.has_room(MAX_PAGE_REQUEST_LEN + 1));
    for _ in 1..MAX_PAGE_LEN / MAX_PAGE_REQUEST_LEN {
        untaken.send(MAX_PAGE_REQUEST_LEN).expect("room");
    }
    untaken.send(1).expect("room");
    assert!(untaken.has_room(MAX_PAGE_REQUEST_LEN - 1));
    assert!(!untaken.has_room(MAX_PAGE_REQUEST_LEN));
    let mut many = Untaken::default();
    for _ in 1..MAX_PAGE_MESSAGES {
        many.send(0).expect("room");
    }
    assert!(many.has_room(0));
    many.send(0).expect("room");
    assert!(!many.has_room(0));

    let mut under_way = UnderWay::default();
    under_way.send(100);
    assert!(under_way.has_room(PAGE_WINDOW - 100, PAGE_WINDOW));
    assert!(!under_way.has_room(PAGE_WINDOW - 99, PAGE_WINDOW));

    let mut took = Took::default();
    assert_eq!(took.take(PAGE_TAKEN_AT_LEAST - 1), None);
    assert_eq!(took.take(1), Some(PAGE_TAKEN_AT_LEAST as u32));
    assert_eq!(took, Took::default());
}

#[test]
fn a_page_takes_no_longer_message_than_a_plugin_may_say() {
    let mut took = Took::default();
    let long = took.message(MAX_PAGE_MESSAGE_LEN + 1);
    assert_eq!(long, Err(PageError::TooLong));
    assert_eq!(took, Took::default(), "it was not taken");
    let longest = cost(MAX_PAGE_MESSAGE_LEN) as u32;
    assert_eq!(took.message(MAX_PAGE_MESSAGE_LEN), Ok(Some(longest)));
    assert_eq!(took.message(5), Ok(None));
}

#[test]
fn a_message_is_kept_by_itself() {
    let mut untaken = Untaken::default();
    let kept = untaken.keep(b"four").expect("room");
    assert_eq!((kept.as_slice(), kept.capacity()), (&b"four"[..], 4));
    assert_eq!(untaken.take(credit(1, 4)), Ok(()));
    let long = vec![0; MAX_PAGE_REQUEST_LEN + 1];
    assert_eq!(untaken.keep(&long), Err(PageError::TooLong));
    assert_eq!(untaken, Untaken::default());
}

#[test]
fn nobody_takes_what_was_not_sent() {
    let mut sent = Untaken::default();
    sent.send(5).expect("room");
    for more in [
        credit(2, 5),
        credit(1, 6),
        credit(0, 0),
        credit(0, 5),
        credit(u32::MAX, u32::MAX),
    ] {
        assert_eq!(sent.take(more), Err(PageError::NotSent), "{more:?}");
    }
    assert_eq!(sent.take(credit(1, 5)), Ok(()));
    assert_eq!(sent, Untaken::default());

    let mut under_way = UnderWay::default();
    under_way.send(cost(5));
    assert_eq!(under_way.take(0), Err(PageError::NotSent));
    assert_eq!(under_way.take(70), Err(PageError::NotSent));
    assert_eq!(under_way.take(69), Ok(()));
    assert_eq!(under_way, UnderWay::default());
}

/// Whatever a page keeps to itself of what it took, the longest message can
/// still come, and a part of a picture unless others are under way.
#[test]
fn a_page_that_reads_is_never_stuck() {
    let part = cost(PAGE_PICTURE_PART_LEN);
    let message = cost(MAX_PAGE_MESSAGE_LEN);
    let (mut took, mut under_way) = (Took::default(), UnderWay::default());
    let mut kept = 0;
    for turn in 0..10_000 {
        let next = cost(turn * 37 % 700);
        assert!(
            under_way.has_room(part, PAGE_PICTURE_WINDOW),
            "{under_way:?}"
        );
        assert!(under_way.has_room(message, PAGE_WINDOW), "{under_way:?}");
        under_way.send(next);
        kept += next;
        if let Some(taken) = took.take(next) {
            assert_eq!(taken as usize, kept);
            assert!(kept >= PAGE_TAKEN_AT_LEAST);
            under_way.take(taken).expect("it was sent");
            kept = 0;
        }
    }
    // And one that does not read gets no more than the window.
    let mut unread = UnderWay::default();
    let mut sent = 0;
    while unread.has_room(message, PAGE_WINDOW) {
        unread.send(message);
        sent += message;
    }
    assert!(sent <= PAGE_WINDOW && sent > PAGE_WINDOW / 2);
}

fn part(name: &str, len: usize, data: &[u8]) -> PagePicture {
    PagePicture {
        name: name.to_owned(),
        len: len as u32,
        data: Bytes::copy_from_slice(data),
    }
}

fn arrived(name: &str, file: Option<&[u8]>) -> Option<ArrivedPicture> {
    Some(ArrivedPicture {
        name: name.to_owned(),
        file: file.map(Bytes::copy_from_slice),
    })
}

#[test]
fn a_picture_comes_in_parts_and_a_new_one_takes_its_place() {
    let mut parts = PictureParts::default();
    assert_eq!(parts.add(&part("a", 3, b"on")), Ok(None));
    assert_eq!(
        parts.add(&part("", 0, b"e")),
        Ok(arrived("a", Some(b"one")))
    );
    // It was replaced while it was on its way.
    assert_eq!(parts.add(&part("a", 3, b"on")), Ok(None));
    assert_eq!(
        parts.add(&part("a", 2, b"up")),
        Ok(arrived("a", Some(b"up")))
    );
    assert_eq!(parts.add(&part("a", 3, b"on")), Ok(None));
    assert_eq!(parts.add(&part("a", 0, b"")), Ok(arrived("a", None)));
    // The rest of one that is gone is a part of nothing.
    assert_eq!(parts.add(&part("", 0, b"e")), Err(PageError::PictureParts));
}

#[test]
fn what_is_no_part_of_a_picture_is_refused() {
    let first = |len, data: &[u8]| PictureParts::default().add(&part("a", len, data));
    let refused = Err(PageError::PictureParts);
    assert_eq!(first(0, b"x"), refused);
    assert_eq!(first(1, b"xx"), refused);
    // Else such a one could come for ever.
    assert_eq!(first(1, b""), refused);
    assert_eq!(first(MAX_PAGE_PICTURE_LEN + 1, b"x"), refused);
    assert_eq!(first(MAX_PAGE_PICTURE_LEN, b"x"), Ok(None));
    let long = vec![0; PAGE_PICTURE_PART_LEN + 1];
    assert_eq!(first(MAX_PAGE_PICTURE_LEN, &long), refused);
    assert_eq!(first(MAX_PAGE_PICTURE_LEN, &long[1..]), Ok(None));
    let nameless = part("", 1, b"x");
    assert_eq!(PictureParts::default().add(&nameless), refused);
}

proptest! {
    /// Every picture is what was sent, however the pictures follow each other,
    /// and nothing is held of those that were given up.
    #[test]
    fn pictures_arrive_as_they_are(
        pictures in prop::collection::vec(
            ("[a-c]", prop::collection::vec(any::<u8>(), 0..200), any::<bool>()),
            1..8,
        ),
        step in 1_usize..80,
    ) {
        let mut parts = PictureParts::default();
        for (name, file, is_given_up) in pictures {
            let mut pieces = file.chunks(step);
            let mut done = parts.add(&part(&name, file.len(), pieces.next().unwrap_or(&[])))?;
            if is_given_up {
                continue;
            }
            for piece in pieces {
                prop_assert_eq!(done, None);
                done = parts.add(&part("", 0, piece))?;
            }
            let file = (!file.is_empty()).then_some(file.as_slice());
            prop_assert_eq!(done, arrived(&name, file));
        }
    }

    /// The two ends count the same, whatever is sent and taken in which order.
    #[test]
    fn what_was_taken_can_be_sent_again(
        steps in prop::collection::vec((any::<bool>(), 0..=MAX_PAGE_REQUEST_LEN), 1..200),
    ) {
        let mut untaken = Untaken::default();
        let mut waiting = std::collections::VecDeque::new();
        for (sends, len) in steps {
            let has_room = waiting.len() < MAX_PAGE_MESSAGES
                && waiting.iter().sum::<usize>() + len <= MAX_PAGE_LEN;
            prop_assert_eq!(untaken.has_room(len), has_room);
            if sends {
                prop_assert_eq!(untaken.send(len).is_ok(), has_room);
                waiting.extend(has_room.then_some(len));
            } else if let Some(len) = waiting.pop_front() {
                prop_assert_eq!(untaken.take(credit(1, len as u32)), Ok(()));
            }
        }
    }
}
