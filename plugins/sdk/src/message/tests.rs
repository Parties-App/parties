use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Said {
    Nothing,
    Raise { to: u64, all: bool },
    Cards([u8; 2], Vec<String>),
    Seats(BTreeMap<u64, Option<(f32, char)>>),
    Inside(Box<Said>),
    Many(Vec<Said>),
    Empty(Vec<()>),
}

const ENOUGH: usize = 1 << 20;

fn written(message: &impl Serialize) -> Vec<u8> {
    write(message, ENOUGH).expect("it can be written")
}

fn deep(depth: usize) -> Vec<u8> {
    // Each is one byte for the choice, and the last one says nothing.
    let inside = written(&Said::Inside(Box::new(Said::Nothing)));
    let mut data = vec![inside[0]; depth];
    data.push(inside[1]);
    data
}

#[test]
fn what_is_written_is_read_back() {
    for said in [
        Said::Nothing,
        Said::Raise {
            to: u64::MAX,
            all: true,
        },
        Said::Cards([1, 52], vec!["Олена".into(), String::new()]),
        Said::Seats(BTreeMap::from([(1, None), (9, Some((-0.5, '♠')))])),
        Said::Inside(Box::new(Said::Many(vec![Said::Nothing; 3]))),
        Said::Empty(vec![(); 70]),
    ] {
        assert_eq!(read(&written(&said)), Ok(said));
    }
}

#[test]
fn a_message_longer_than_allowed_is_not_written() {
    let text = "x".repeat(100);
    // One byte says how long it is.
    assert_eq!(write(&text, 101).map(|data| data.len()), Ok(101));
    let (len, most) = (101, 100);
    assert_eq!(write(&text, 100), Err(SendError::TooLong { len, most }));
}

#[test]
fn what_cannot_be_written_is_an_error() {
    #[derive(Serialize)]
    struct Flat {
        #[serde(flatten)]
        more: BTreeMap<String, u8>,
    }
    let flat = Flat {
        more: BTreeMap::from([("a".to_owned(), 1)]),
    };
    let refused = write(&flat, ENOUGH);
    assert!(matches!(refused, Err(SendError::Unwritable(_))));
}

#[test]
fn bytes_that_are_no_message_are_an_error() {
    let whole = written(&Said::Cards([1, 2], vec!["three".into()]));
    for len in 0..whole.len() {
        assert_eq!(read::<Said>(&whole[..len]), Err(NotAMessage::Garbled));
    }
    let more = [whole, vec![0]].concat();
    assert_eq!(read::<Said>(&more), Err(NotAMessage::TooMuch));
    // No such choice, and no such truth.
    assert_eq!(read::<Said>(&[200]), Err(NotAMessage::Garbled));
    assert_eq!(read::<bool>(&[7]), Err(NotAMessage::Garbled));
}

/// Every message of two bytes, and many longer ones: none may panic.
#[test]
fn no_bytes_make_it_panic() {
    for first in 0..=u8::MAX {
        for second in 0..=u8::MAX {
            let _ = read::<Said>(&[first, second]);
        }
    }
    let mut state = 1_u64;
    for len in (0..64).cycle().take(50_000) {
        let bytes: Vec<u8> = (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                // Small ones are choices and lengths more often.
                (state % 23) as u8
            })
            .collect();
        let _ = read::<Said>(&bytes);
    }
}

#[test]
fn a_message_deep_in_itself_is_refused_before_the_stack_ends() {
    // Each of them is a choice, and what is in it lies one deeper.
    assert!(read::<Said>(&deep(MAX_DEPTH - 1)).is_ok());
    assert_eq!(read::<Said>(&deep(MAX_DEPTH)), Err(NotAMessage::TooDeep));
    assert_eq!(read::<Said>(&deep(ENOUGH)), Err(NotAMessage::TooDeep));
}

/// A list that says it has four billion things that take no byte each.
#[test]
fn a_list_of_nothing_ends() {
    let just = written(&vec![(); MAX_THINGS]);
    assert_eq!(
        read::<Vec<()>>(&just).map(|list| list.len()),
        Ok(MAX_THINGS)
    );
    let more = written(&vec![(); MAX_THINGS + 1]);
    assert_eq!(read::<Vec<()>>(&more), Err(NotAMessage::TooManyThings));
    let endless = [0xff, 0xff, 0xff, 0xff, 0x0f];
    assert_eq!(read::<Vec<()>>(&endless), Err(NotAMessage::TooManyThings));
}

/// As long as a message can be, and as full: a pair is one thing of the list, and
/// what is in it is none of any list.
#[test]
fn a_message_that_can_be_sent_has_never_too_many_things() {
    let most = crate::server::MAX_MESSAGE_LEN;
    let pairs = vec![[(1_u8, true)]; (most - 3) / 2];
    let data = write(&pairs, most).expect("it can be sent");
    assert!(data.len() > most - 3);
    assert_eq!(read(&data), Ok(pairs));
}

/// What a list claims to have sets no memory aside: its length is not passed
/// on.
#[test]
fn a_claimed_length_is_not_believed() {
    struct Hint(Option<usize>);
    impl<'de> Deserialize<'de> for Hint {
        fn deserialize<D: serde::Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
            struct Look;
            impl<'de> serde::de::Visitor<'de> for Look {
                type Value = Hint;
                fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                    formatter.write_str("a list")
                }
                fn visit_seq<A: serde::de::SeqAccess<'de>>(
                    self,
                    list: A,
                ) -> Result<Hint, A::Error> {
                    Ok(Hint(list.size_hint()))
                }
            }
            reader.deserialize_seq(Look)
        }
    }
    let hint = read::<Hint>(&[0xff, 0xff, 0xff, 0xff, 0x0f]);
    assert_eq!(hint.map(|hint| hint.0), Ok(None));
}
