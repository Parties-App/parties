//! What a player of music needs of a page: a list whose rows can be moved, a
//! text that is read out, and that a page differs from another by every word of
//! it.

use parties_plugin_api::page::{
    Action, Axis, Button, Changed, Clock, Difference, Element, Label, Link, Node, Page, Picture,
    Scroll, Sides, Style, Text, TextAlign, TextField, TextRole, Weight,
};
use parties_proto::v2::plugin_argument::Value;

use crate::pages::{allowed, label, message, node, plain, with};

/// A list with these rows, two others beside it and one in a row of it.
fn list(movable: bool) -> Page {
    let scroll = |movable| {
        let axis = Axis::Vertical;
        Element::Scroll(Scroll { axis, movable })
    };
    allowed(vec![
        node("root", Element::Column, &[1, 2, 3]),
        node("list", scroll(movable), &[4, 5, 6]),
        node("fixed", scroll(false), &[7, 8]),
        node("column", Element::Column, &[9, 10]),
        node("a", Element::Row, &[11, 12]),
        node("b", Element::Row, &[]),
        node("c", Element::Row, &[]),
        node("d", Element::Row, &[]),
        node("e", Element::Row, &[]),
        node("f", Element::Row, &[]),
        node("g", Element::Row, &[]),
        node("inside", Element::Row, &[]),
        node("beside", Element::Row, &[]),
    ])
}

fn moved_to(key: &str, before: Option<&str>) -> Action {
    Action::MovedTo(key.to_owned(), before.map(str::to_owned))
}

#[test]
fn a_row_of_a_movable_list_goes_to_every_place_there_is() {
    let page = list(true);
    for key in ["a", "b", "c"] {
        // Where it is as well: before the one that follows it, or at the end.
        // Nothing stands before itself.
        for before in [Some("a"), Some("b"), Some("c"), None] {
            let is_taken = page.takes(&moved_to(key, before));
            assert_eq!(is_taken, before != Some(key), "{key} to {before:?}");
        }
        // The rows of other lists, what lies in a row, the list, and nothing.
        for before in ["d", "f", "inside", "list", "root", "x", "", "a\u{202e}"] {
            let action = moved_to(key, Some(before));
            assert!(!page.takes(&action), "{key} to {before}");
        }
    }
}

#[test]
fn nothing_else_of_a_page_is_moved() {
    let page = list(true);
    // Rows of a list that is not movable and of a column, what lies in a row,
    // the list itself, the root, and what is not on the page.
    for key in ["d", "f", "inside", "list", "root", "x", "", "a\u{202e}"] {
        for before in [None, Some("a"), Some("e"), Some(key)] {
            let action = moved_to(key, before);
            assert!(!page.takes(&action), "{key} to {before:?}");
        }
    }
    for page in [list(false), Page::default()] {
        assert!(!page.takes(&moved_to("a", None)));
        assert!(!page.takes(&moved_to("a", Some("b"))));
    }
}

/// A plugin may have drawn another page by the time it hears of them.
#[test]
fn of_other_actions_only_the_action_is_looked_at() {
    let page = list(true);
    assert!(page.takes(&Action::Pressed("x".to_owned())));
    assert!(page.takes(&Action::Moved("x".to_owned(), 1.0)));
    assert!(!page.takes(&Action::Moved("x".to_owned(), f32::NAN)));
}

fn line(text: Text, said: bool) -> Element {
    Element::Text(Label {
        text,
        role: TextRole::Body,
        lines: 0,
        align: TextAlign::Start,
        said,
    })
}

/// A page with these in it, each with its key.
fn lines(lines: &[(&str, Element)]) -> Page {
    let children: Vec<_> = (1..).take(lines.len()).collect();
    let nodes = lines.iter().map(|(key, line)| node(key, line.clone(), &[]));
    let root = node("root", Element::Column, &children);
    allowed([root].into_iter().chain(nodes).collect())
}

fn said(before: &Page, after: &Page) -> Vec<Text> {
    after.said_after(Some(before)).cloned().collect()
}

#[test]
fn a_text_that_is_another_one_or_came_later_is_said() {
    let points = |points: f64| message(vec![Value::Number(points)]);
    let before = lines(&[
        ("same", line(plain("same"), true)),
        ("turn", line(plain("Your turn"), true)),
        ("quiet", line(plain("one"), false)),
        ("points", line(points(1.0), true)),
        ("symbol", Element::Icon("heart".to_owned())),
    ]);
    let after = lines(&[
        ("points", line(points(2.0), true)),
        ("came", line(plain("came"), true)),
        ("silent", line(plain("silent"), false)),
        ("same", line(plain("same"), true)),
        ("quiet", line(plain("two"), false)),
        ("turn", line(plain("Wait"), true)),
        ("symbol", line(plain("a heart"), true)),
    ]);
    // In the order of the page, and nothing that is not to be said.
    let expected = [points(2.0), plain("came"), plain("Wait"), plain("a heart")];
    assert_eq!(said(&before, &after), expected);
    assert!(said(&after, &after).is_empty());
}

#[test]
fn the_look_of_a_text_and_that_it_is_said_are_no_change() {
    let before = lines(&[("a", line(plain("a"), false)), ("b", Element::Divider)]);
    let label = Label {
        text: plain("a"),
        role: TextRole::Title,
        lines: 2,
        align: TextAlign::Center,
        said: true,
    };
    let after = lines(&[("b", Element::Divider), ("a", Element::Text(label))]);
    assert!(said(&before, &after).is_empty());
}

/// What a run shows first is not news, also when a page of the run before it is
/// still on the screen.
#[test]
fn on_the_first_page_of_a_run_nothing_is_said() {
    let page = |text: &str| lines(&[("a", line(plain(text), true))]);
    let runs = [
        [page("Your turn"), page("Wait")],
        [page("Your turn"), page("You won")],
    ];
    let mut heard = Vec::new();
    for run in &runs {
        let mut before = None;
        for page in run {
            heard.extend(page.said_after(before).cloned());
            before = Some(page);
        }
    }
    assert_eq!(heard, [plain("Wait"), plain("You won")]);
    // One that was empty but for its root is a page, and so is one that was
    // empty altogether.
    let first = page("a");
    assert_eq!(said(&lines(&[]), &first), [plain("a")]);
    assert_eq!(said(&Page::default(), &first), [plain("a")]);
}

/// The name is what is read of a text, so it is what is said, and what has to
/// change. What stands there may.
#[test]
fn of_a_text_with_a_name_the_name_is_said() {
    let page = |name: Option<&str>, text: &str| {
        let of_text = Node {
            name: name.map(plain),
            ..node("it", line(plain(text), true), &[])
        };
        allowed(vec![node("root", Element::Column, &[1]), of_text])
    };
    let before = page(Some("You won 40"), "+40");
    assert_eq!(
        said(&before, &page(Some("You lost"), "+40")),
        [plain("You lost")]
    );
    assert!(said(&before, &page(Some("You won 40"), "40")).is_empty());
    assert_eq!(said(&before, &page(None, "+40")), [plain("+40")]);
    assert!(said(&page(None, "+40"), &page(Some("+40"), "40")).is_empty());
}

/// A line that is cleared has nothing to say. What stands there afterwards is
/// another text, also when it is the one from before.
#[test]
fn of_a_text_that_became_empty_nothing_is_said() {
    let of = |text: &str| lines(&[("a", line(plain(text), true))]);
    let (full, empty) = (of("Added"), of(""));
    assert!(said(&full, &empty).is_empty());
    assert_eq!(said(&empty, &full), [plain("Added")]);
    // One of which nothing is left is empty, and so is what an empty name says.
    assert!(said(&full, &of("\u{202e}")).is_empty());
    let mut nodes = lines(&[("a", line(plain("Removed"), true))])
        .nodes()
        .to_vec();
    nodes[1].name = Some(plain("\u{202e}"));
    assert!(said(&full, &allowed(nodes)).is_empty());
}

/// Each thing a node can say, changed by itself.
#[test]
fn every_word_of_a_node_makes_a_difference() {
    let scroll = |axis, movable| Element::Scroll(Scroll { axis, movable });
    let field = |icon: Option<&str>, clear| {
        Element::TextField(TextField {
            label: plain("Search"),
            value: String::new(),
            most: 9,
            icon: icon.map(str::to_owned),
            clear,
        })
    };
    let button = |bare| {
        Element::Button(Button {
            label: plain("Skip"),
            icon: Some("next".to_owned()),
            face: None,
            bare,
            weight: Weight::Quiet,
            enabled: true,
        })
    };
    let aligned = |role, align| {
        Element::Text(Label {
            text: plain("a"),
            role,
            lines: 0,
            align,
            said: false,
        })
    };
    let text = |role| aligned(role, TextAlign::Start);
    let link = |role| {
        let (label, url) = (plain("a"), "https://example.org".to_owned());
        Element::Link(Link { label, url, role })
    };
    let clock = |role| {
        let (target_ms, up) = (0, true);
        Element::Clock(Clock {
            target_ms,
            up,
            role,
        })
    };
    let vertical = scroll(Axis::Vertical, false);
    for (before, after) in [
        (vertical.clone(), scroll(Axis::Vertical, true)),
        (vertical, scroll(Axis::Horizontal, false)),
        (field(None, false), field(Some("search"), false)),
        (field(Some("search"), false), field(Some("heart"), false)),
        (field(None, false), field(None, true)),
        (button(false), button(true)),
        (label(plain("a")), line(plain("a"), true)),
        (text(TextRole::Body), text(TextRole::Strong)),
        (text(TextRole::Label), text(TextRole::Detail)),
        (
            text(TextRole::Body),
            aligned(TextRole::Body, TextAlign::Center),
        ),
        (
            aligned(TextRole::Body, TextAlign::Center),
            aligned(TextRole::Body, TextAlign::End),
        ),
        (link(TextRole::Body), link(TextRole::Detail)),
        (clock(TextRole::Number), clock(TextRole::Label)),
    ] {
        let expected = Changed {
            key: "it".to_owned(),
            name: None,
            element: Some(after.clone()),
            style: None,
        };
        differs(with(before, |_| {}), with(after, |_| {}), expected);
    }
}

/// Also that it has none any more. What the node is does not matter for it.
#[test]
fn the_name_of_a_node_makes_a_difference() {
    for element in [
        Element::Icon("heart".to_owned()),
        Element::Image(Picture::Given("cover".to_owned())),
    ] {
        for (before, after) in [
            (None, Some("A cover")),
            (Some("A cover"), Some("Another")),
            (Some("A cover"), None),
        ] {
            let page = |name: Option<&str>| {
                let mut nodes = with(element.clone(), |_| {});
                nodes[1].name = name.map(plain);
                nodes
            };
            let expected = Changed {
                key: "it".to_owned(),
                name: Some(after.map(plain)),
                element: None,
                style: None,
            };
            differs(page(before), page(after), expected);
        }
    }
    // It comes with a node that is new.
    let mut nodes = with(Element::Row, |_| {});
    nodes[1].name = Some(plain("A group"));
    let page = allowed(nodes);
    let difference = Difference::between(&Page::default(), &page);
    assert_eq!(Page::default().apply(difference), Ok(page));
}

#[test]
fn every_side_of_a_padding_makes_a_difference() {
    let sides = |top, right, bottom, left| Sides {
        top,
        right,
        bottom,
        left,
    };
    for padding in [
        sides(1.0, 0.0, 0.0, 0.0),
        sides(0.0, 1.0, 0.0, 0.0),
        sides(0.0, 0.0, 1.0, 0.0),
        sides(0.0, 0.0, 0.0, 1.0),
    ] {
        let expected = Changed {
            key: "it".to_owned(),
            name: None,
            element: None,
            style: Some(Style {
                padding,
                ..Style::default()
            }),
        };
        let after = with(Element::Row, |style| style.padding = padding);
        differs(with(Element::Row, |_| {}), after, expected);
    }
}

/// These two pages differ in this and in nothing else, and with it one becomes
/// the other.
fn differs(before: Vec<Node>, after: Vec<Node>, expected: Changed) {
    let (before, after) = (allowed(before), allowed(after));
    let difference = Difference::between(&before, &after);
    let expected = Difference {
        changed: vec![expected],
        ..Difference::default()
    };
    assert_eq!(difference, expected);
    assert_eq!(before.apply(difference), Ok(after));
}
