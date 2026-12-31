//! A page from the first look to the last press.

use std::time::Instant;

use parties_plugin_api::page::{
    Action, Axis, Changed, Difference, Element, Page, Picture, Scroll, Sides, TextAlign, TextRole,
};
use parties_plugin_host::client::{Member, PageEnd};
use parties_plugin_host::limits::WAKE_AFTER_AT_LEAST;
use parties_proto::plugins::page::PageError;
use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;
use parties_proto::v2::{
    PageCredit, PluginArgument, PluginMessage, PluginMoment, PluginMomentPart,
};
use thread_priority::{ThreadPriority, get_current_thread_priority, set_current_thread_priority};

use crate::sketch::{NOW, Sketch, context, load, new_host, plain, start, text};

fn keys(page: &Page) -> Vec<&str> {
    page.nodes().iter().map(|node| node.key.as_str()).collect()
}

#[tokio::test]
async fn a_press_goes_to_the_server_part_and_its_answer_onto_the_page() {
    let mut sketch = Sketch::open().await;
    let first = sketch.news().await.page.expect("the first page");
    assert_eq!(first.new.len(), 3);
    assert_eq!(keys(sketch.page.page()), ["root", "hello", "press"]);
    assert_eq!(
        text(sketch.page.page(), "hello").as_deref(),
        Some("Hello Olena")
    );

    assert!(sketch.page.act(Action::Pressed("press".to_owned())));
    assert_eq!(sketch.message().await, "pressed press");

    // Only what is new is in the difference, and then only what changed.
    sketch.tell("answer one");
    let second = sketch.news().await.page.expect("a page");
    let new: Vec<_> = second.new.iter().map(|new| new.key.as_str()).collect();
    assert_eq!(new, ["answer"]);
    assert_eq!(second.new[0].spot.index, 2);
    assert!(second.gone.is_empty() && second.moved.is_empty() && second.changed.is_empty());
    sketch.tell("answer two");
    let third = sketch.news().await.page.expect("a page");
    let expected = Difference {
        changed: vec![Changed {
            key: "answer".to_owned(),
            name: None,
            element: Some(element(sketch.page.page(), "answer")),
            style: None,
        }],
        ..Difference::default()
    };
    assert_eq!(third, expected);
    assert_eq!(text(sketch.page.page(), "answer").as_deref(), Some("two"));

    // What is given out makes the same page for whoever keeps one.
    let theirs = Page::default().apply(first).expect("it fits");
    let theirs = theirs.apply(second).expect("it fits");
    assert_eq!(&theirs.apply(third).expect("it fits"), sketch.page.page());
    assert_eq!(sketch.close().await, PageEnd::Closed);
}

fn element(page: &Page, key: &str) -> Element {
    let node = page.nodes().iter().find(|node| node.key == key);
    node.expect("it is there").element.clone()
}

#[tokio::test]
async fn everything_that_happens_is_heard_in_its_order() {
    let mut sketch = Sketch::open().await;
    assert_eq!(sketch.ask("heard").await, "context");
    let key = |key: &str| key.to_owned();
    sketch.page.members(vec![Member {
        id: 1,
        name: "Olena".to_owned(),
    }]);
    for action in [
        Action::Pressed(key("a")),
        Action::Entered(key("b"), key("text")),
        Action::Toggled(key("c"), true),
        Action::Moved(key("d"), 0.5),
        Action::Pressed(key("e")),
    ] {
        assert!(sketch.page.act(action));
    }
    sketch.page.context(context("uk"));
    // What a press sends comes in between.
    assert_eq!(sketch.ask("heard").await, "pressed a");
    assert_eq!(sketch.message().await, "pressed e");
    let heard = sketch.message().await;
    let expected =
        "members:1 pressed:a entered:b:text toggled:c:true moved:d:0.5 pressed:e context";
    assert_eq!(heard, expected);
    assert_eq!(sketch.ask("time").await, NOW.to_string());
}

/// The rows of the list, in their order.
fn rows(page: &Page) -> Vec<&str> {
    let nodes = page.nodes();
    let queue = nodes.iter().find(|node| node.key == "queue");
    let children = queue.expect("a list").children.iter();
    children
        .map(|row| nodes[*row as usize].key.as_str())
        .collect()
}

#[tokio::test]
async fn a_row_that_a_person_moved_is_moved_by_the_plugin() {
    let mut sketch = Sketch::open().await;
    assert_eq!(sketch.ask("heard").await, "context");
    sketch.tell("draw list a b c");
    let is_list = |page: &Page| keys(page).contains(&"queue");
    sketch.until(is_list).await;
    assert_eq!(rows(sketch.page.page()), ["a", "b", "c"]);

    let moved_to = |key: &str, before: Option<&str>| {
        Action::MovedTo(key.to_owned(), before.map(str::to_owned))
    };
    // No row, what lies in one, no list, and before itself and what is no row.
    for (key, before) in [
        ("x", None),
        ("a name", Some("b")),
        ("news", None),
        ("a", Some("a")),
        ("a", Some("news")),
    ] {
        let is_heard = sketch.page.act(moved_to(key, before));
        assert!(!is_heard, "{key} to {before:?}");
    }
    let before = sketch.page.page().clone();
    assert!(sketch.page.act(moved_to("a", None)));
    // It lies where it was until the plugin says otherwise.
    assert_eq!(sketch.page.page(), &before);
    let difference = sketch.news().await.page.expect("a page");
    assert_eq!(difference.moved.len(), 1);
    assert_eq!(difference.moved[0].key, "a");
    let after = sketch.page.page();
    assert_eq!(rows(after), ["b", "c", "a"]);
    let said: Vec<_> = after.said_after(Some(&before)).cloned().collect();
    assert_eq!(said, [plain("a moved")]);
    // Between two others, by the name of the one behind it.
    assert!(sketch.page.act(moved_to("a", Some("c"))));
    sketch.until(|page| rows(page) == ["b", "a", "c"]).await;
    // Where it is already: the plugin hears of it, and nothing moves.
    assert!(sketch.page.act(moved_to("a", Some("c"))));
    // Of all that was asked for only this came to the plugin.
    let heard = sketch.ask("heard").await;
    assert_eq!(heard, "moved-to:a:the end moved-to:a:c moved-to:a:c");
    assert_eq!(rows(sketch.page.page()), ["b", "a", "c"]);
}

/// Every word of a page gets out of the sandbox as the plugin said it.
#[tokio::test]
async fn a_page_says_everything_a_page_can_say() {
    let mut sketch = Sketch::open().await;
    sketch.tell("draw list a");
    let is_list = |page: &Page| keys(page).contains(&"queue");
    sketch.until(is_list).await;
    let page = sketch.page.page();
    let padding = Sides {
        top: 8.0,
        right: 12.0,
        bottom: 16.0,
        left: 20.0,
    };
    assert_eq!(page.nodes()[0].style.padding, padding);
    let scroll = Scroll {
        axis: Axis::Vertical,
        movable: true,
    };
    assert_eq!(element(page, "queue"), Element::Scroll(scroll));
    let Element::TextField(field) = element(page, "search") else {
        panic!("a field");
    };
    assert_eq!(field.icon.as_deref(), Some("search"));
    assert!(field.clear);
    let cover = Picture::Packed("cover.png".to_owned());
    assert_eq!(element(page, "cover"), Element::Image(cover));
    let name = |key: &str| {
        let node = page.nodes().iter().find(|node| node.key == key);
        node.expect("a node").name.clone()
    };
    assert_eq!(name("cover"), Some(plain("A cover")));
    assert_eq!(name("a"), Some(plain("Song a")));
    assert_eq!(name("news"), None);
    let Element::Button(skip) = element(page, "skip") else {
        panic!("a button");
    };
    assert!(skip.bare);
    let since = PluginMoment {
        at_ms: 1_800_000_000_000,
        part: PluginMomentPart::DayAndTime.into(),
    };
    let label = PluginMessage {
        id: "skip".to_owned(),
        arguments: vec![PluginArgument {
            name: "since".to_owned(),
            value: Some(Value::Moment(since)),
        }],
    };
    assert_eq!(skip.label.kind, Some(Kind::Message(label)));
    let role = |key: &str| match element(page, key) {
        Element::Clock(clock) => clock.role,
        Element::Link(link) => link.role,
        other => panic!("{other:?}"),
    };
    assert_eq!(role("left"), TextRole::Strong);
    assert_eq!(role("link"), TextRole::Caption);
    let look = |key: &str| match element(page, key) {
        Element::Text(label) => (label.role, label.align, label.said),
        other => panic!("{other:?}"),
    };
    let news = (TextRole::Body, TextAlign::Center, true);
    assert_eq!(look("news"), news);
    let name = (TextRole::Label, TextAlign::Start, false);
    assert_eq!(look("a name"), name);
    let place = (TextRole::Detail, TextAlign::End, false);
    assert_eq!(look("a place"), place);
}

#[tokio::test]
async fn a_page_is_drawn_when_it_says_that_it_changed() {
    let mut sketch = Sketch::open().await;
    sketch.news().await;
    sketch.tell("remember quietly");
    // The next word of the page comes after that, and brings no page.
    sketch.ask("time").await;
    assert_eq!(keys(sketch.page.page()), ["root", "hello", "press"]);
    // The same page again is nothing new.
    sketch.tell("draw greeting");
    sketch
        .until(|page| text(page, "answer").as_deref() == Some("quietly"))
        .await;
}

#[tokio::test]
async fn the_page_wakes_once_and_at_the_last_time_it_said() {
    let mut sketch = Sketch::open().await;
    sketch.news().await;
    assert_eq!(sketch.ask("heard").await, "context");
    // The hour is replaced, and nobody is woken within less than 33 ms.
    let start = Instant::now();
    sketch.tell("wake 3600000 0");
    let is_awake = |page: &Page| text(page, "answer").as_deref() == Some("awake");
    sketch.until(is_awake).await;
    assert!(start.elapsed() >= WAKE_AFTER_AT_LEAST);
    tokio::time::sleep(3 * WAKE_AFTER_AT_LEAST).await;
    assert_eq!(sketch.ask("heard").await, "tick");
}

#[tokio::test]
async fn whoever_was_refused_hears_when_there_is_room() {
    let mut sketch = Sketch::open().await;
    sketch.news().await;
    assert_eq!(sketch.ask("heard").await, "context");
    // One message was sent and not taken.
    let taken = |messages, bytes| PageCredit { messages, bytes };
    sketch.page.taken(taken(1, 7)).expect("it was sent");
    sketch.tell("send 65 1");
    // It was refused before anything is taken.
    sketch.settled().await;
    for _ in 0..64 {
        assert_eq!(sketch.message().await, "x");
    }
    assert_eq!(sketch.page.taken(taken(65, 65)), Err(PageError::NotSent));
    sketch.page.taken(taken(1, 1)).expect("it was sent");
    let heard = sketch.ask("heard").await;
    assert_eq!(heard, "sent:64 room");
}

#[tokio::test]
async fn what_the_page_takes_can_be_asked_for() {
    let mut sketch = Sketch::open().await;
    sketch.news().await;
    let before = sketch.page.usage();
    assert!(before.memory > 0 && before.memory < before.memory_limit);
    sketch.tell("x-memory 5");
    sketch.ask("time").await;
    let after = sketch.page.usage();
    assert!(after.memory >= before.memory + (5 << 20), "{after:?}");
    assert!(after.processor >= before.processor);
    assert!(!after.processor.is_zero());
}

/// Nothing a page does comes before a thread that carries a voice. On Linux
/// this shows only that the page has a thread that can be asked: every ordinary
/// one is said to have the same priority there.
#[tokio::test]
async fn a_page_runs_on_a_thread_of_low_priority() {
    let lowest = std::thread::spawn(|| {
        set_current_thread_priority(ThreadPriority::Min).expect("it may be lowered");
        get_current_thread_priority().expect("it has one")
    });
    let lowest = lowest.join().expect("it has one");
    let host = new_host();
    let (seen, sees) = std::sync::mpsc::channel();
    let mut start = start(load(&host).await, "en");
    // The page itself asks for the time.
    start.now = std::sync::Arc::new(move || {
        let priority = get_current_thread_priority();
        let _ = seen.send(priority.expect("it has one"));
        NOW
    });
    let mut sketch = Sketch::with(host.open(start).expect("a place"));
    assert_eq!(sketch.ask("time").await, NOW.to_string());
    assert_eq!(sees.recv().expect("it asked"), lowest);
}
