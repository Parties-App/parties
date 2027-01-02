//! What waits between a page and its client, each at its bound and beyond.

use std::time::Duration;

use parties_proto::limits::{MAX_PAGE_MESSAGE_LEN, MAX_PAGE_REQUEST_LEN, PAGE_TAKEN_AT_LEAST};

use parties_plugin_api::limits::UNSEEN_SOUND_EVERY;
use parties_plugin_api::page::{Axis, Cues, Element, Node, Scroll, Style};

use super::*;

pub(in crate::client) fn context(language: &str) -> Context {
    Context {
        me: member(1),
        place: Size {
            width: 1.0,
            height: 1.0,
        },
        touch: false,
        dark: false,
        still: false,
        seen: true,
        language: language.to_owned(),
    }
}

fn member(id: u64) -> Member {
    Member {
        id,
        name: format!("member-{id}"),
    }
}

/// A desk whose page has heard of its place.
fn desk() -> Desk {
    let mut desk = Desk::new(context("en"));
    assert_eq!(desk.next(), Some(Input::Context(context("en"))));
    desk
}

fn all(desk: &mut Desk) -> Vec<Input> {
    std::iter::from_fn(|| desk.next()).collect()
}

fn pressed(key: &str) -> Action {
    Action::Pressed(key.to_owned())
}

fn typed(key: &str, text: &str) -> Action {
    Action::Typed(key.to_owned(), text.to_owned())
}

#[test]
fn only_the_newest_place_and_names_wait() {
    let mut desk = desk();
    desk.context(context("de"));
    assert!(desk.action(pressed("a")));
    desk.members(vec![member(1)]);
    desk.context(context("uk"));
    desk.members(vec![member(2)]);
    let expected = [
        Input::Context(context("uk")),
        Input::Action(pressed("a")),
        Input::Members(vec![member(2)]),
    ];
    assert_eq!(all(&mut desk), expected);
    let many = |count: usize| (0..count as u64).map(member).collect();
    desk.members(many(MAX_PAGE_MEMBERS + 1));
    let most = Input::Members(many(MAX_PAGE_MEMBERS));
    assert_eq!(all(&mut desk), [most]);
}

#[test]
fn of_what_is_typed_and_moved_only_the_last_waits() {
    let mut desk = desk();
    let moved = |value| Action::Moved("volume".to_owned(), value);
    for action in [
        typed("name", "o"),
        typed("name", "ol"),
        typed("other", "x"),
        // It is not before what came in between.
        typed("name", "ole"),
        moved(0.1),
        moved(0.2),
        pressed("a"),
        pressed("a"),
    ] {
        assert!(desk.action(action));
    }
    let expected = [
        typed("name", "ol"),
        typed("other", "x"),
        typed("name", "ole"),
        moved(0.2),
        pressed("a"),
        pressed("a"),
    ];
    assert_eq!(all(&mut desk), expected.map(Input::Action));
}

/// A list whose rows can be moved, in this order.
fn list(rows: [&str; 3]) -> Page {
    let node = |key: &str, element, children| Node {
        key: key.to_owned(),
        name: None,
        element,
        style: Style::default(),
        children,
    };
    let list = Element::Scroll(Scroll {
        axis: Axis::Vertical,
        movable: true,
    });
    let rows = rows.map(|key| node(key, Element::Divider, Vec::new()));
    let nodes = [node("list", list, vec![1, 2, 3])].into_iter().chain(rows);
    Page::check(nodes.collect()).expect("a page")
}

fn moved_to(key: &str, before: Option<&str>) -> Action {
    Action::MovedTo(key.to_owned(), before.map(str::to_owned))
}

/// A desk whose client has a list with these rows.
fn desk_with(rows: [&str; 3]) -> Desk {
    let mut desk = desk();
    desk.publish(list(rows));
    desk.news();
    desk
}

#[test]
fn a_row_is_moved_on_the_page_the_client_took_last() {
    let mut desk = desk();
    // Before there is a page, and while nobody took it.
    assert!(!desk.action(moved_to("a", None)));
    desk.publish(list(["a", "b", "c"]));
    assert!(!desk.action(moved_to("a", None)));
    desk.news();
    assert!(desk.action(moved_to("a", Some("c"))));
    // The last place of a row is the one that counts.
    assert!(desk.action(moved_to("a", None)));
    assert!(desk.action(moved_to("b", Some("a"))));
    // Before itself, before what is no row, and what is none.
    for (key, before) in [
        ("a", Some("a")),
        ("a", Some("x")),
        ("a", Some("list")),
        ("x", None),
        ("list", Some("a")),
    ] {
        assert!(!desk.action(moved_to(key, before)), "{key} to {before:?}");
    }
    let expected = [moved_to("a", None), moved_to("b", Some("a"))];
    assert_eq!(all(&mut desk), expected.map(Input::Action));

    // The client has the old order until it takes the new one.
    desk.publish(list(["b", "c", "x"]));
    assert!(desk.action(moved_to("a", None)));
    desk.news();
    assert!(!desk.action(moved_to("a", None)));
    assert!(desk.action(moved_to("x", Some("b"))));
    // Once it has it, nothing new does not take it away.
    desk.news();
    assert!(desk.action(moved_to("c", None)));
}

/// The plugin has the first move by then, and the page shows it later or
/// already: either way the last wish of the person is where the row is to stand.
#[test]
fn a_row_that_is_put_back_after_its_move_was_heard_is_heard_of_again() {
    let there = moved_to("b", None);
    let back = moved_to("b", Some("c"));
    let hears = |desk: &mut Desk, action: &Action| {
        assert!(desk.action(action.clone()));
        assert_eq!(all(desk), [Input::Action(action.clone())]);
    };
    // The page the client has shows nothing of it yet.
    let mut desk = desk_with(["a", "b", "c"]);
    hears(&mut desk, &there);
    hears(&mut desk, &back);
    // There is one that does, and the client did not take it yet.
    let mut desk = desk_with(["a", "b", "c"]);
    hears(&mut desk, &there);
    desk.publish(list(["a", "c", "b"]));
    hears(&mut desk, &back);
    // It did, and the person puts it back twice.
    let mut desk = desk_with(["a", "b", "c"]);
    hears(&mut desk, &there);
    desk.publish(list(["a", "c", "b"]));
    desk.news();
    hears(&mut desk, &back);
    hears(&mut desk, &there);
}

/// Also when the last one leads back to where it was. One before the move of
/// another row stays, for that row may stand beside it.
#[test]
fn of_two_moves_of_a_row_the_last_one_waits() {
    let mut desk = desk_with(["a", "b", "c"]);
    let back = moved_to("b", Some("c"));
    assert!(desk.action(moved_to("b", None)));
    assert!(desk.action(back.clone()));
    assert_eq!(all(&mut desk), [Input::Action(back.clone())]);

    let moves = [moved_to("b", None), moved_to("a", Some("b")), back];
    for action in moves.clone() {
        assert!(desk.action(action));
    }
    assert_eq!(all(&mut desk), moves.map(Input::Action));
}

#[test]
fn so_many_actions_wait() {
    let mut desk = desk();
    let count = (0..100).filter(|_| desk.action(pressed("a"))).count();
    assert_eq!(count, MAX_PAGE_ACTIONS);
    desk.next().expect("one waits");
    assert!(desk.action(typed("a", "")));
    assert!(!desk.action(pressed("a")));
    // What takes the place of the last needs none.
    assert!(desk.action(typed("a", "b")));
    all(&mut desk);
    assert!(!desk.action(Action::Moved("a".to_owned(), f32::NAN)));
    assert_eq!(all(&mut desk), []);
}

#[test]
fn the_server_part_says_so_much_and_the_server_hears_what_was_taken() {
    let mut desk = desk();
    let long = vec![0; MAX_PAGE_MESSAGE_LEN];
    assert_eq!(
        desk.message(&[&long[..], &[0]].concat()),
        Err(PageError::TooLong)
    );
    let mut left = PAGE_WINDOW;
    while left >= cost(long.len()) {
        desk.message(&long).expect("there is room");
        left -= cost(long.len());
    }
    let rest = vec![0; left - cost(0)];
    desk.message(&rest).expect("exactly as much as fits");
    assert_eq!(desk.message(&[]), Err(PageError::NoRoom));

    // Every byte is given back, a little later at most.
    let mut given_back = 0;
    while let Some(Input::Message(_)) = desk.next() {
        let (news, _) = desk.news();
        given_back += news.taken.map_or(0, |taken| taken as usize);
    }
    assert!(given_back > PAGE_WINDOW - PAGE_TAKEN_AT_LEAST);
    desk.message(&long).expect("there is room again");
}

#[test]
fn what_nobody_told_the_server_adds_up() {
    let mut desk = desk();
    let half = vec![0; PAGE_TAKEN_AT_LEAST];
    for _ in 0..3 {
        desk.message(&half).expect("there is room");
    }
    all(&mut desk);
    let (news, _) = desk.news();
    assert_eq!(news.taken, Some(3 * cost(half.len()) as u32));
    assert_eq!(desk.news(), (News::default(), None));
}

#[test]
fn a_page_sends_until_nobody_takes_it_and_hears_when_somebody_did() {
    let mut desk = desk();
    let long = || vec![0; MAX_PAGE_REQUEST_LEN];
    let send = |desk: &mut Desk, data: Vec<u8>| desk.send(&data, || true);
    // 256 KiB of them.
    let count = (0..100).filter(|_| send(&mut desk, long())).count();
    assert_eq!(count, 16);
    assert!(!send(&mut desk, vec![0]));
    assert_eq!(all(&mut desk), []);
    // Room for the short one and not for the long one that was refused.
    let taken = |messages, bytes| PageCredit { messages, bytes };
    desk.taken(taken(1, 100)).expect("it was sent");
    assert_eq!(all(&mut desk), []);
    desk.taken(taken(1, long().len() as u32))
        .expect("it was sent");
    assert_eq!(all(&mut desk), [Input::Room]);
    // It is told once, and not when it was not refused.
    desk.taken(taken(1, 1)).expect("it was sent");
    assert_eq!(all(&mut desk), []);
}

#[test]
fn a_page_that_hears_nothing_is_told_once_that_there_is_room() {
    let mut desk = desk();
    let long = vec![0; MAX_PAGE_REQUEST_LEN];
    while desk.send(&long, || true) {}
    // It is busy, and somebody takes one after the other: each time there is
    // room for what is refused again.
    for _ in 0..100 {
        let taken = PageCredit {
            messages: 1,
            bytes: MAX_PAGE_REQUEST_LEN as u32,
        };
        desk.taken(taken).expect("it was sent");
        while desk.send(&long, || true) {}
        drop(desk.news());
    }
    assert_eq!(all(&mut desk), [Input::Room]);
}

#[test]
fn a_message_that_is_never_sent_waits_for_no_room() {
    let mut desk = desk();
    assert!(!desk.send(&vec![0; MAX_PAGE_REQUEST_LEN + 1], || true));
    // Nor does one that was only too early.
    assert!(!desk.send(&[0], || false));
    assert!(desk.send(&[0], || true));
    let taken = PageCredit {
        messages: 1,
        bytes: 1,
    };
    desk.taken(taken).expect("it was sent");
    assert_eq!(all(&mut desk), []);
}

#[test]
fn a_server_that_takes_what_it_was_not_sent_makes_nothing_grow() {
    let mut desk = desk();
    let mut sent = 0;
    for _ in 0..1000 {
        if desk.send(&vec![0; MAX_PAGE_REQUEST_LEN], || true) {
            sent += 1;
            let taken = PageCredit {
                messages: 1,
                bytes: MAX_PAGE_REQUEST_LEN as u32,
            };
            desk.taken(taken).expect("it was counted");
        }
    }
    assert_eq!(sent, MAX_PAGE_MESSAGES);
    let (news, _) = desk.news();
    assert_eq!(news.messages.len(), MAX_PAGE_MESSAGES);
    assert!(desk.send(&[0], || true));
}

/// Whoever plays them is to say so once; it is no news by itself.
#[test]
fn a_name_that_is_of_no_sound_is_remembered_and_not_said() {
    let mut desk = desk();
    let long = format!("{}.wav", "a".repeat(5_000));
    for name in ["deal.ogg", "../deal.wav", "", &long] {
        assert!(!desk.cue(name));
        assert!(!desk.has_news());
        // Nor is it there for whoever asks without being woken.
        assert_eq!(desk.news(), (News::default(), None));
    }
    assert!(desk.cue("deal.wav"));
    let (news, _) = desk.news();
    assert_eq!(news.sounds, ["deal.wav"]);
    assert!(news.no_sound);
    assert_eq!(desk.news(), (News::default(), None));
    // A page is news as well.
    desk.cue("deal.ogg");
    desk.publish(Page::default());
    assert!(desk.news().0.no_sound);
}

/// A page that puts off hearing that nobody sees it gains nothing by that.
#[test]
fn a_sound_is_of_a_page_that_is_seen_and_knows_it() {
    let mut desk = desk();
    let is_seen = |desk: &Desk| {
        let mut answer = None;
        desk.may_cue(|is_seen| {
            answer = Some(is_seen);
            true
        });
        answer.expect("there is room")
    };
    assert!(is_seen(&desk));
    for seen in [false, true] {
        desk.context(seen_or_not(seen));
        assert!(!is_seen(&desk), "{seen}");
        assert!(desk.next().is_some());
        assert_eq!(is_seen(&desk), seen);
    }
}

fn seen_or_not(seen: bool) -> Context {
    Context {
        seen,
        ..context("en")
    }
}

/// Whatever happens in whatever order: of a page nobody sees two sounds are ten
/// seconds apart. A change of its context is no new beginning, and neither is a
/// new run of its code.
#[test]
fn no_order_of_things_gives_an_unseen_page_a_second_sound() {
    const STEPS: u32 = 6;
    const KINDS: u32 = 6;
    for order in 0..KINDS.pow(STEPS) {
        let (mut desk, mut cues) = (desk(), Cues::default());
        let (mut now, mut seen, mut last) = (Duration::ZERO, true, None);
        for step in 0..STEPS {
            match order / KINDS.pow(step) % KINDS {
                kind @ 0..=1 => {
                    seen = kind == 1;
                    desk.context(seen_or_not(seen));
                }
                2 => drop(desk.next()),
                3 => now += Duration::from_secs(4),
                4 => desk = Desk::new(seen_or_not(seen)),
                _ if desk.may_cue(|is_seen| cues.takes(now, is_seen)) && !seen => {
                    let is_apart = last.is_none_or(|last| now - last >= UNSEEN_SOUND_EVERY);
                    assert!(is_apart, "order {order}, step {step}");
                    last = Some(now);
                }
                _ => {}
            }
        }
    }
}

#[test]
fn of_sounds_and_pages_nobody_takes_few_wait() {
    let mut desk = desk();
    for _ in 0..100 {
        if desk.may_cue(|_| true) {
            desk.cue("deal.wav");
        }
        desk.publish(Page::default());
        desk.fault(PageFault::Empty);
        desk.fault(PageFault::TooDeep);
    }
    let (news, page) = desk.news();
    assert_eq!(news.sounds.len(), PAGE_SOUNDS_A_SECOND);
    assert_eq!(news.fault, Some(PageFault::TooDeep));
    assert_eq!(page.as_deref(), Some(&Page::default()));
    assert_eq!(desk.news(), (News::default(), None));
}
