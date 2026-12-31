//! The rules of a page, each at its number and one beyond.

use parties_plugin_api::limits::{
    MAX_DEGREES, MAX_FIELD_CHARS, MAX_ICON_NAME_LEN, MAX_MEASURE, MAX_NAME_LEN, MAX_PAGE_DEPTH,
    MAX_PAGE_KEY_LEN, MAX_PAGE_MEMBERS, MAX_PAGE_NODES, MAX_PAGE_TEXT_CHARS, MAX_PAGE_TEXT_LEN,
    MAX_SCALE, MAX_SHARE,
};
use parties_plugin_api::page::{
    Button, Color, Element, Entrance, Fill, Label, Length, Link, Node, NodeFault, Page, PageFault,
    Picture, Placement, Progress, ProgressValue, Shape, Sides, Size, Style, Text, TextAlign,
    TextField, TextRole, Timed, Weight, is_packed_sound,
};
use parties_proto::limits::{
    MAX_PAGE_PICTURE_NAME, MAX_PLUGIN_MOMENT_MS, MAX_PLUGIN_TEXT_ARGUMENTS,
};
use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;
use parties_proto::v2::{PluginArgument, PluginMessage, PluginMoment, PluginMomentPart};

pub fn node(key: &str, element: Element, children: &[u32]) -> Node {
    Node {
        key: key.to_owned(),
        name: None,
        element,
        style: Style::default(),
        children: children.to_vec(),
    }
}

pub fn plain(text: &str) -> Text {
    Text {
        kind: Some(Kind::Plain(text.to_owned())),
    }
}

pub fn message(arguments: Vec<Value>) -> Text {
    let arguments = arguments.into_iter().map(|value| PluginArgument {
        name: "a".to_owned(),
        value: Some(value),
    });
    let message = PluginMessage {
        id: "m".to_owned(),
        arguments: arguments.collect(),
    };
    Text {
        kind: Some(Kind::Message(message)),
    }
}

pub fn label(text: Text) -> Element {
    Element::Text(Label {
        text,
        role: TextRole::Body,
        lines: 0,
        align: TextAlign::Start,
        said: false,
    })
}

/// A picture that is decoration.
pub fn image(picture: Picture) -> Element {
    Element::Image(picture)
}

/// A column with one thing in it.
pub fn with(element: Element, change: impl FnOnce(&mut Style)) -> Vec<Node> {
    let mut style = Style::default();
    change(&mut style);
    let inner = Node {
        style,
        ..node("it", element, &[])
    };
    vec![node("root", Element::Column, &[1]), inner]
}

pub fn allowed(nodes: Vec<Node>) -> Page {
    Page::check(nodes).unwrap_or_else(|fault| panic!("{fault}"))
}

pub fn refused(nodes: Vec<Node>) -> PageFault {
    Page::check(nodes).expect_err("it is refused")
}

/// What is wrong with a node.
pub fn fault(nodes: Vec<Node>) -> NodeFault {
    match refused(nodes) {
        PageFault::Node { fault, .. } => fault,
        other => panic!("{other}"),
    }
}

/// A column with so many lines in it.
pub fn wide(count: usize) -> Vec<Node> {
    let children: Vec<_> = (1..u32::try_from(count).expect("few")).collect();
    let lines = children
        .iter()
        .map(|index| node(&index.to_string(), Element::Divider, &[]));
    let root = node("root", Element::Column, &children);
    [root].into_iter().chain(lines).collect()
}

/// So many columns in each other.
fn deep(count: usize) -> Vec<Node> {
    let last = u32::try_from(count).expect("few");
    let columns = (1..=last).map(|next| {
        let children = if next < last { vec![next] } else { Vec::new() };
        node(&next.to_string(), Element::Column, &children)
    });
    columns.collect()
}

#[test]
fn a_page_has_so_many_nodes_and_so_deep_and_no_more() {
    assert_eq!(allowed(wide(MAX_PAGE_NODES)).nodes().len(), MAX_PAGE_NODES);
    let more = MAX_PAGE_NODES + 1;
    assert_eq!(refused(wide(more)), PageFault::TooManyNodes(more));
    allowed(deep(MAX_PAGE_DEPTH));
    assert_eq!(refused(deep(MAX_PAGE_DEPTH + 1)), PageFault::TooDeep);
    assert_eq!(refused(Vec::new()), PageFault::Empty);
}

#[test]
fn the_nodes_are_one_tree() {
    let column = |key, children: &[u32]| node(key, Element::Column, children);
    for (nodes, expected) in [
        (vec![column("a", &[1])], NodeFault::Child(1)),
        (vec![column("a", &[0])], NodeFault::Child(0)),
        (vec![column("a", &[u32::MAX])], NodeFault::Child(u32::MAX)),
        // Behind its parent and in front of itself.
        (
            vec![column("a", &[1]), column("b", &[2]), column("c", &[1])],
            NodeFault::Child(1),
        ),
        (
            vec![column("a", &[1, 1]), column("b", &[])],
            NodeFault::TwoParents,
        ),
        (
            vec![column("a", &[1, 2]), column("b", &[2]), column("c", &[])],
            NodeFault::TwoParents,
        ),
        (
            vec![column("a", &[]), column("b", &[])],
            NodeFault::NoParent,
        ),
        (
            vec![column("a", &[1]), column("a", &[])],
            NodeFault::KeyTwice,
        ),
        (
            vec![node("a", Element::Divider, &[1]), column("b", &[])],
            NodeFault::HoldsNothing,
        ),
    ] {
        assert_eq!(fault(nodes), expected);
    }
}

#[test]
fn the_order_of_the_list_makes_no_other_page() {
    let column = |key, children: &[u32]| node(key, Element::Column, children);
    let [a, b, c, d] = ["a", "b", "c", "d"];
    let by_depth = vec![
        column(a, &[1, 2]),
        column(b, &[3]),
        column(c, &[]),
        column(d, &[]),
    ];
    let in_order = vec![
        column(a, &[1, 3]),
        column(b, &[2]),
        column(d, &[]),
        column(c, &[]),
    ];
    assert_eq!(allowed(by_depth), allowed(in_order.clone()));
    assert_eq!(allowed(in_order.clone()).nodes(), in_order);
}

#[test]
fn no_scene_lies_in_another() {
    let scene = || {
        Element::Scene(Size {
            width: 9.0,
            height: 9.0,
        })
    };
    let around = |middle: Element| {
        vec![
            node("a", scene(), &[1]),
            node("b", middle, &[2]),
            node("c", scene(), &[]),
        ]
    };
    assert_eq!(fault(around(scene())), NodeFault::SceneInScene);
    assert_eq!(fault(around(Element::Row)), NodeFault::SceneInScene);
    // Beside each other they can be, also one behind the inside of another.
    allowed(vec![
        node("root", Element::Row, &[1, 2]),
        node("a", scene(), &[3]),
        node("b", scene(), &[]),
        node("c", Element::Row, &[]),
    ]);
}

#[test]
fn a_key_has_a_length() {
    for (len, is_allowed) in [
        (0, false),
        (1, true),
        (MAX_PAGE_KEY_LEN, true),
        (MAX_PAGE_KEY_LEN + 1, false),
    ] {
        let nodes = vec![node(&"k".repeat(len), Element::Row, &[])];
        let checked = Page::check(nodes);
        assert_eq!(checked.is_ok(), is_allowed, "{len}");
    }
}

/// Texts of so many bytes in all, of every kind of them.
fn texts(len: usize) -> Vec<Node> {
    let mut left = len - "root".len();
    let (mut nodes, mut children) = (Vec::new(), Vec::new());
    for index in 1.. {
        let key = format!("{index:04}");
        let text = "x".repeat((left - 4).min(MAX_PAGE_TEXT_CHARS));
        left -= 4 + text.len();
        nodes.push(node(&key, label(plain(&text)), &[]));
        children.push(index);
        if left == 0 {
            break;
        }
        // Something has to be left for the last key.
        assert!(left > 4);
    }
    nodes.insert(0, node("root", Element::Column, &children));
    nodes
}

#[test]
fn all_texts_of_a_page_together_have_a_length() {
    allowed(texts(MAX_PAGE_TEXT_LEN));
    assert_eq!(
        refused(texts(MAX_PAGE_TEXT_LEN + 1)),
        PageFault::TooMuchText
    );
}

#[test]
fn a_page_names_so_many_members() {
    let page = |count: usize| {
        let mut nodes = wide(count / 8 + 2);
        for (member, node) in (0..count as u64).step_by(8).zip(&mut nodes[1..]) {
            let last = (member + 8).min(count as u64);
            node.element = label(message((member..last).map(Value::MemberId).collect()));
        }
        nodes
    };
    let most = allowed(page(MAX_PAGE_MEMBERS));
    assert_eq!(most.names().members.len(), MAX_PAGE_MEMBERS);
    assert_eq!(
        refused(page(MAX_PAGE_MEMBERS + 1)),
        PageFault::TooManyMembers
    );
    // The same one again is no other.
    let mut again = page(MAX_PAGE_MEMBERS);
    again[1].element = Element::Avatar(MAX_PAGE_MEMBERS as u64 - 1);
    allowed(again);
}

#[test]
fn a_text_keeps_the_rules_of_every_text_of_a_plugin() {
    let checked = |text| Page::check(with(label(text), |_| {}));
    assert!(checked(plain(&"ї".repeat(MAX_PAGE_TEXT_CHARS))).is_ok());
    assert!(checked(plain(&"ї".repeat(MAX_PAGE_TEXT_CHARS + 1))).is_err());
    let numbers = |count: usize, number: f64| message(vec![Value::Number(number); count]);
    assert!(checked(numbers(MAX_PLUGIN_TEXT_ARGUMENTS, 1.0)).is_ok());
    assert!(checked(numbers(MAX_PLUGIN_TEXT_ARGUMENTS + 1, 1.0)).is_err());
    assert!(checked(numbers(1, f64::NAN)).is_err());
    let part = PluginMomentPart::Day.into();
    let moment = |at_ms| message(vec![Value::Moment(PluginMoment { at_ms, part })]);
    assert!(checked(moment(MAX_PLUGIN_MOMENT_MS)).is_ok());
    assert!(checked(moment(MAX_PLUGIN_MOMENT_MS + 1)).is_err());
    assert!(checked(Text::default()).is_err());
}

/// The next number of its kind.
fn beyond(number: f32) -> f32 {
    if number > 0.0 {
        number.next_up()
    } else {
        number.next_down()
    }
}

/// The two places of a style.
const PLACES: [fn(&mut Style, Placement); 2] = [
    |style, place| style.place = Some(place),
    |style, place| {
        style.entrance = Some(Entrance {
            place: Some(place),
            opacity: 1.0,
        });
    },
];

/// Whether a style with this number in it is allowed.
fn is_allowed(set: impl Fn(&mut Style, f32), number: f32) -> bool {
    Page::check(with(Element::Row, |style| set(style, number))).is_ok()
}

/// The number at both ends of its range, one beyond each, and none.
fn has_range(what: &str, least: f32, most: f32, set: impl Fn(&mut Style, f32)) {
    for number in [least, most] {
        assert!(is_allowed(&set, number), "{what}: {number}");
        assert!(!is_allowed(&set, beyond(number)), "{what}: beyond {number}");
    }
    for number in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(!is_allowed(&set, number), "{what}: {number}");
    }
}

#[test]
fn every_number_of_a_style_is_in_its_range() {
    has_range("width", 0.0, MAX_MEASURE, |style, number| {
        style.width = Length::Pixels(number);
    });
    has_range("height", 0.0, MAX_SHARE, |style, number| {
        style.height = Length::Share(number);
    });
    has_range("gap", 0.0, MAX_MEASURE, |style, number| style.gap = number);
    type Side = fn(&mut Sides) -> &mut f32;
    let sides: [(&str, Side); 4] = [
        ("padding at the top", |sides| &mut sides.top),
        ("padding at the right", |sides| &mut sides.right),
        ("padding at the bottom", |sides| &mut sides.bottom),
        ("padding at the left", |sides| &mut sides.left),
    ];
    for (what, side) in sides {
        has_range(what, 0.0, MAX_MEASURE, |style, number| {
            *side(&mut style.padding) = number;
        });
    }
    has_range("radius", 0.0, MAX_MEASURE, |style, number| {
        style.radius = number;
    });
    has_range("opacity", 0.0, 1.0, |style, number| style.opacity = number);
    has_range("entrance", 0.0, 1.0, |style, number| {
        style.entrance = Some(Entrance {
            place: None,
            opacity: number,
        });
    });
    has_range("fill", -MAX_DEGREES, MAX_DEGREES, |style, number| {
        let color = Color::Rgba([0; 4]);
        style.fill = Some(Fill::Linear {
            degrees: number,
            from: color,
            to: color,
        });
    });
}

#[test]
fn every_number_of_a_place_is_in_its_range() {
    let middle = Placement {
        x: 0.0,
        y: 0.0,
        degrees: 0.0,
        scale: 1.0,
        above: i16::MAX,
    };
    type Set = fn(&mut Placement, f32);
    let numbers: [(&str, f32, f32, Set); 4] = [
        ("x", -MAX_MEASURE, MAX_MEASURE, |place, number| {
            place.x = number;
        }),
        ("y", -MAX_MEASURE, MAX_MEASURE, |place, number| {
            place.y = number;
        }),
        ("degrees", -MAX_DEGREES, MAX_DEGREES, |place, number| {
            place.degrees = number;
        }),
        ("scale", 0.0, MAX_SCALE, |place, number| {
            place.scale = number;
        }),
    ];
    for (what, least, most, set) in numbers {
        for put in PLACES {
            has_range(what, least, most, |style, number| {
                let mut place = middle;
                set(&mut place, number);
                put(style, place);
            });
        }
    }
}

pub fn is_page(element: Element) -> bool {
    Page::check(with(element, |_| {})).is_ok()
}

#[test]
fn a_scene_has_an_extent() {
    for (side, is_allowed) in [
        (1.0, true),
        (1.0_f32.next_down(), false),
        (MAX_MEASURE, true),
        (MAX_MEASURE.next_up(), false),
        (f32::NAN, false),
    ] {
        for (width, height) in [(side, 9.0), (9.0, side)] {
            let scene = Element::Scene(Size { width, height });
            assert_eq!(is_page(scene), is_allowed, "{width} {height}");
        }
    }
}

#[test]
fn progress_is_between_nothing_and_everything() {
    let is_progress = |value| {
        is_page(Element::Progress(Progress {
            label: plain("a track"),
            shape: Shape::Bar,
            value,
        }))
    };
    assert!(is_progress(ProgressValue::Fixed(0.0)));
    assert!(is_progress(ProgressValue::Fixed(1.0)));
    assert!(!is_progress(ProgressValue::Fixed(1.0_f32.next_up())));
    assert!(!is_progress(ProgressValue::Fixed(f32::NAN)));
    let timed = |start_ms, end_ms| Timed {
        start_ms,
        end_ms,
        paused_at_ms: None,
    };
    for value in [ProgressValue::Timed, ProgressValue::Left] {
        assert!(is_progress(value(timed(5, 5))));
        assert!(!is_progress(value(timed(6, 5))));
    }
}

#[test]
fn a_field_takes_what_is_in_it() {
    let is_field = |most: u16, len: usize| {
        is_page(Element::TextField(TextField {
            label: plain("search"),
            value: "ї".repeat(len),
            most,
            icon: None,
            clear: false,
        }))
    };
    assert!(is_field(MAX_FIELD_CHARS, MAX_FIELD_CHARS.into()));
    assert!(!is_field(MAX_FIELD_CHARS + 1, 0));
    assert!(!is_field(0, 0));
    assert!(is_field(3, 3));
    assert!(!is_field(3, 4));
}

#[test]
fn names_and_links_are_what_they_say() {
    let packed = |name: &str| is_page(image(Picture::Packed(name.to_owned())));
    assert!(packed("cards/ace.png"));
    assert!(packed("a.webp"));
    for name in [
        "", "a.wav", "a.svg", "../a.png", "/a.png", "C:/a.png", "a\\b.png", "con.png",
    ] {
        assert!(!packed(name), "{name}");
    }
    // The path in the package has `assets/` before it.
    let long = "p".repeat(MAX_NAME_LEN - "assets/.png".len());
    assert!(packed(&format!("{long}.png")));
    assert!(!packed(&format!("{long}p.png")));
    let given = |len: usize| is_page(image(Picture::Given("ї".repeat(len))));
    assert!(!given(0));
    assert!(given(MAX_PAGE_PICTURE_NAME));
    assert!(!given(MAX_PAGE_PICTURE_NAME + 1));
    let icon = |name: &str| is_page(Element::Icon(name.to_owned()));
    assert!(icon("arrow-left-2"));
    assert!(icon(&"i".repeat(MAX_ICON_NAME_LEN)));
    assert!(!icon(&"i".repeat(MAX_ICON_NAME_LEN + 1)));
    assert!(!icon("") && !icon("Arrow") && !icon("a/b"));
    let link = |url: &str| {
        is_page(Element::Link(Link {
            label: plain("more"),
            url: url.to_owned(),
            role: TextRole::Body,
        }))
    };
    assert!(link("https://example.org/a"));
    for url in [
        "",
        "example.org",
        "javascript:alert(1)",
        "file:///c",
        "https://example.org a",
    ] {
        assert!(!link(url), "{url}");
    }
    assert!(is_packed_sound("deal.wav"));
    assert!(!is_packed_sound("deal.png") && !is_packed_sound("../deal.wav"));
}

#[test]
fn the_face_and_the_symbol_of_a_button_are_looked_at() {
    let button = |icon: Option<&str>, face: Option<Picture>| {
        is_page(Element::Button(Button {
            label: plain("ace"),
            icon: icon.map(str::to_owned),
            face,
            bare: true,
            weight: Weight::Quiet,
            enabled: true,
        }))
    };
    // A symbol alone, too, where there is none, or a picture.
    assert!(button(Some("card"), None));
    assert!(button(None, None));
    assert!(button(
        Some("card"),
        Some(Picture::Packed("ace.png".to_owned()))
    ));
    assert!(!button(Some("Card"), None));
    assert!(!button(None, Some(Picture::Given(String::new()))));
}

#[test]
fn a_page_says_what_it_uses() {
    let mut nodes = wide(6);
    nodes[1].element = Element::Avatar(7);
    let named = vec![Value::MemberId(8), Value::Number(9.0), Value::MemberId(7)];
    nodes[2].element = label(message(named));
    nodes[3].element = image(Picture::Given("cover".to_owned()));
    nodes[4].element = image(Picture::Packed("a.png".to_owned()));
    let page = allowed(nodes);
    let names = page.names();
    assert_eq!(names.members.into_iter().collect::<Vec<_>>(), [7, 8]);
    assert_eq!(names.given.into_iter().collect::<Vec<_>>(), ["cover"]);
    assert_eq!(names.packed.into_iter().collect::<Vec<_>>(), ["a.png"]);
}

#[test]
fn a_page_with_as_much_as_it_may_have_takes_a_few_mebibytes() {
    // Beside its texts it has so many nodes, each with two of the longest
    // messages, one of them in its name.
    let node = size_of::<Node>() + size_of::<u32>();
    let arguments = MAX_PLUGIN_TEXT_ARGUMENTS * size_of::<PluginArgument>();
    let most = MAX_PAGE_NODES * (node + 2 * arguments) + MAX_PAGE_TEXT_LEN;
    assert!(most <= 3 * 1024 * 1024, "{most} bytes");
}
