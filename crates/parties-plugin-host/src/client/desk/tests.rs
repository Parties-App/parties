//! What waits between a page and its client, each at its bound and beyond.

use parties_proto::limits::{MAX_PAGE_MESSAGE_LEN, MAX_PAGE_REQUEST_LEN, PAGE_TAKEN_AT_LEAST};

use parties_plugin_api::page::{Axis, Element, Node, Scroll, Style};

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
    // Where it is, before what is no row, and what is none.
    for (key, before) in [
        ("c", None),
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
    desk.publish(list(["b", "c", "a"]));
    assert!(desk.action(moved_to("a", None)));
    desk.news();
    assert!(!desk.action(moved_to("a", None)));
    assert!(desk.action(moved_to("a", Some("b"))));
    // Once it has it, nothing new does not take it away.
    desk.news();
    assert!(desk.action(moved_to("c", None)));
}

#[test]
fn a_move_that_is_taken_back_is_not_heard_of() {
    // Before the row that follows it, and before itself.
    for back in [Some("b"), Some("a")] {
        let mut desk = desk_with(["a", "b", "c"]);
        assert!(desk.action(moved_to("a", Some("c"))));
        assert!(!desk.action(moved_to("a", back)));
        assert_eq!(all(&mut desk), []);
    }
    // Also when something came in between, which stays, as the moves of others
    // do; and whatever cannot be done takes nothing back.
    let mut desk = desk_with(["a", "b", "c"]);
    for action in [
        moved_to("c", Some("a")),
        moved_to("b", None),
        pressed("c"),
        moved_to("c", Some("b")),
    ] {
        assert!(desk.action(action));
    }
    assert!(!desk.action(moved_to("b", Some("x"))));
    assert!(!desk.action(moved_to("c", None)));
    let expected = [moved_to("b", None), pressed("c")];
    assert_eq!(all(&mut desk), expected.map(Input::Action));
}

/// What nobody hears of leaves its place to others, and no more than that.
#[test]
fn a_move_that_is_taken_back_makes_room() {
    let mut desk = desk_with(["a", "b", "c"]);
    assert!(desk.action(moved_to("a", None)));
    let fill = |desk: &mut Desk| (0..100).filter(|_| desk.action(pressed("b"))).count();
    assert_eq!(fill(&mut desk), MAX_PAGE_ACTIONS - 1);
    assert!(!desk.action(moved_to("a", Some("b"))));
    assert_eq!(fill(&mut desk), 1);
    // The second time nothing is there to take back.
    assert!(!desk.action(moved_to("a", Some("b"))));
    assert_eq!(fill(&mut desk), 0);
    assert_eq!(all(&mut desk).len(), MAX_PAGE_ACTIONS);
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

#[test]
fn of_sounds_and_pages_nobody_takes_few_wait() {
    let mut desk = desk();
    for _ in 0..100 {
        desk.cue("deal.wav");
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
