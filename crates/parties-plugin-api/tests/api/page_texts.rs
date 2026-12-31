//! What the texts, the names and the values of a page are made of, how long they
//! are, and that none is forgotten.

use parties_plugin_api::limits::{
    MAX_FIELD_CHARS, MAX_ICON_NAME_LEN, MAX_PAGE_LINK_LEN, MAX_PAGE_NODES, MAX_PAGE_TEXT_CHARS,
    MAX_PAGE_TEXT_LEN,
};
use parties_plugin_api::page::{
    Button, Element, Link, Node, NodeFault, Page, PageFault, Picture, Progress, ProgressValue,
    Shape, Slider, Text, TextField, TextRole, Toggle, Weight,
};
use parties_proto::limits::{MAX_PAGE_PICTURE_NAME, MAX_PAGE_PICTURES, MAX_PLUGIN_TEXT_KEY_CHARS};
use parties_proto::text::FORBIDDEN_IN_NAMES;
use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;
use parties_proto::v2::{PluginArgument, PluginMessage};

use crate::pages::{
    allowed, fault, image, is_page, label, message, node, plain, refused, wide, with,
};

/// Everything a person can read or hear, with this as what they do: a node with
/// each element that has a text, and one with a name. That a new kind is asked
/// whether it has a text is for the compiler, in `Element::text`.
fn labelled(text: &Text) -> [Node; 8] {
    let label_of = || text.clone();
    let [text, button, field, slider, toggle, progress, link] = [
        label(label_of()),
        Element::Button(Button {
            label: label_of(),
            icon: None,
            face: None,
            bare: false,
            weight: Weight::Normal,
            enabled: true,
        }),
        Element::TextField(TextField {
            label: label_of(),
            value: String::new(),
            most: 1,
            icon: None,
            clear: true,
        }),
        Element::Slider(Slider {
            label: label_of(),
            value: 0.0,
            least: 0.0,
            most: 1.0,
            step: 0.0,
            enabled: true,
        }),
        Element::Toggle(Toggle {
            label: label_of(),
            on: true,
            enabled: true,
        }),
        Element::Progress(Progress {
            label: label_of(),
            shape: Shape::Bar,
            value: ProgressValue::Fixed(0.0),
        }),
        Element::Link(Link {
            label: label_of(),
            url: "https://example.org".to_owned(),
            role: TextRole::Body,
        }),
    ]
    .map(|element| node("it", element, &[]));
    let named = Node {
        name: Some(label_of()),
        ..node("it", Element::Row, &[])
    };
    [text, button, field, slider, toggle, progress, link, named]
}

/// A page with only this in it.
fn alone(node: Node) -> Vec<Node> {
    vec![crate::pages::node("root", Element::Column, &[1]), node]
}

/// A field with this symbol in front of what is written.
fn field_with(icon: &str) -> Element {
    Element::TextField(TextField {
        label: plain("search"),
        value: String::new(),
        most: 9,
        icon: Some(icon.to_owned()),
        clear: true,
    })
}

#[test]
fn the_symbol_of_a_field_has_a_name_of_a_symbol() {
    assert!(is_page(field_with("arrow-left-2")));
    assert!(is_page(field_with(&"i".repeat(MAX_ICON_NAME_LEN))));
    let long = "i".repeat(MAX_ICON_NAME_LEN + 1);
    for name in ["", "Search", "a/b", &long] {
        assert!(!is_page(field_with(name)), "{name:?}");
    }
}

/// Whether so many bytes for each of these are counted: as many as fit into a
/// page pass, and a tenth more do not.
fn counts(len: usize, element: Element) {
    counts_node(len, &node("it", element, &[]));
}

fn counts_node(len: usize, one: &Node) {
    let page = |count: usize| {
        let mut nodes = wide(count + 1);
        for node in &mut nodes[1..] {
            *node = Node {
                key: node.key.clone(),
                ..one.clone()
            };
        }
        nodes
    };
    // The keys and what else is in it take a part.
    allowed(page(MAX_PAGE_TEXT_LEN * 9 / 10 / len));
    let more = page(MAX_PAGE_TEXT_LEN * 11 / 10 / len);
    assert_eq!(refused(more), PageFault::TooMuchText, "{one:?}");
}

#[test]
fn every_label_and_every_name_is_held_to_the_rules_of_a_text() {
    for node in labelled(&plain(&"x".repeat(MAX_PAGE_TEXT_CHARS))) {
        allowed(alone(node.clone()));
        counts_node(MAX_PAGE_TEXT_CHARS, &node);
    }
    for node in labelled(&plain(&"x".repeat(MAX_PAGE_TEXT_CHARS + 1))) {
        let is_long = matches!(fault(alone(node.clone())), NodeFault::Text(_));
        assert!(is_long, "{node:?}");
    }
    for node in labelled(&message(vec![Value::MemberId(7)])) {
        let page = allowed(alone(node.clone()));
        assert!(page.names().members.contains(&7), "{node:?}");
    }
}

/// Neither takes the place of the other in the sum, nor among the members.
#[test]
fn a_label_counts_beside_the_name_of_its_node() {
    let of = |member: u64| message(vec![Value::MemberId(member)]);
    let both = |name: Text, text: Text| Node {
        name: Some(name),
        ..node("it", label(text), &[])
    };
    let half = || plain(&"x".repeat(MAX_PAGE_TEXT_CHARS / 2));
    counts_node(MAX_PAGE_TEXT_CHARS, &both(half(), half()));
    let page = allowed(alone(both(of(7), of(8))));
    let members: Vec<_> = page.names().members.into_iter().collect();
    assert_eq!(members, [7, 8]);
    for (name, text) in [(Text::default(), of(1)), (of(1), Text::default())] {
        assert!(matches!(fault(alone(both(name, text))), NodeFault::Text(_)));
    }
}

#[test]
fn what_is_read_of_a_node_is_its_name_or_its_text() {
    let read = |name: Option<&str>, element| {
        let node = Node {
            name: name.map(plain),
            ..node("it", element, &[])
        };
        node.read().cloned()
    };
    let text = || label(plain("+40"));
    assert_eq!(read(None, text()), Some(plain("+40")));
    assert_eq!(read(Some("You won 40"), text()), Some(plain("You won 40")));
    for element in [
        Element::Row,
        Element::Icon("heart".to_owned()),
        image(Picture::Given("cover".to_owned())),
        Element::Avatar(7),
    ] {
        assert_eq!(read(None, element.clone()), None, "{element:?}");
        assert_eq!(read(Some("a"), element), Some(plain("a")));
    }
}

/// Of what a person can use they always hear what it is. Of everything else an
/// empty name says that nothing is read, also one that only the page emptied.
#[test]
fn an_empty_name_hides_nothing_that_can_be_used() {
    let label = plain("Label");
    for node in labelled(&label)
        .into_iter()
        .filter(|node| node.name.is_none())
    {
        let is_used = matches!(
            node.element,
            Element::Button(_)
                | Element::Link(_)
                | Element::TextField(_)
                | Element::Slider(_)
                | Element::Toggle(_)
        );
        for name in ["", "\u{202e}\u{feff}"] {
            let named = Node {
                name: Some(plain(name)),
                ..node.clone()
            };
            let page = allowed(alone(named));
            let read = page.nodes()[1].read().cloned();
            let expected = if is_used { &label } else { &plain("") };
            assert_eq!(read.as_ref(), Some(expected), "{:?}", node.element);
        }
        // A message is not empty as far as anybody knows here.
        let named = Node {
            name: Some(message(Vec::new())),
            ..node
        };
        assert_eq!(named.read(), named.name.as_ref());
    }
}

#[test]
fn every_name_and_value_counts() {
    let field = TextField {
        label: plain(""),
        value: "x".repeat(1000),
        most: MAX_FIELD_CHARS,
        icon: None,
        clear: false,
    };
    // Without its symbol more of these fit than are tried.
    let short_field = TextField {
        value: "x".repeat(200),
        icon: Some("i".repeat(MAX_ICON_NAME_LEN)),
        ..field.clone()
    };
    let link = Link {
        label: plain(""),
        url: format!("https://example.org/{}", "x".repeat(980)),
        role: TextRole::Body,
    };
    let button = Button {
        label: plain(&"x".repeat(950)),
        icon: Some("i".repeat(50)),
        face: None,
        bare: false,
        weight: Weight::Normal,
        enabled: true,
    };
    // The names of four bytes for each character, of which there are fewer.
    let long = "😀".repeat(MAX_PLUGIN_TEXT_KEY_CHARS);
    let argument = |name: &str, len: usize| PluginArgument {
        name: name.to_owned(),
        value: Some(Value::Text("x".repeat(len))),
    };
    let message = |id: &str, arguments: Vec<PluginArgument>| {
        let id = id.to_owned();
        let kind = Some(Kind::Message(PluginMessage { id, arguments }));
        label(Text { kind })
    };
    // Each about 1,000 bytes, so that 250 of them fit and 270 do not.
    counts(1000, Element::TextField(field));
    counts(200 + MAX_ICON_NAME_LEN, Element::TextField(short_field));
    counts(1000, Element::Link(link));
    counts(1000, Element::Button(button));
    counts(1000, message("m", vec![argument("a", 1000)]));
    counts(256, message(&long, Vec::new()));
    counts(256, message("m", vec![argument(&long, 0)]));
    // The names of pictures and symbols are shorter.
    for element in [
        Element::Icon("i".repeat(MAX_ICON_NAME_LEN)),
        image(Picture::Given("p".repeat(MAX_PAGE_PICTURE_NAME))),
        image(Picture::Packed(format!("{}.png", "p".repeat(100)))),
    ] {
        let mut nodes = wide(MAX_PAGE_NODES);
        // Together with the names they are too long, and without them not.
        let free = MAX_PAGE_TEXT_LEN / MAX_PAGE_NODES - 40;
        for (index, node) in nodes.iter_mut().enumerate() {
            node.key = format!("{index:0free$}");
        }
        allowed(nodes.clone());
        for node in &mut nodes[1..] {
            node.element = element.clone();
        }
        assert_eq!(refused(nodes), PageFault::TooMuchText, "{element:?}");
    }
}

/// A message with one argument.
fn says(id: &str, name: &str, value: &str) -> Text {
    let argument = PluginArgument {
        name: name.to_owned(),
        value: Some(Value::Text(value.to_owned())),
    };
    let message = PluginMessage {
        id: id.to_owned(),
        arguments: vec![argument],
    };
    Text {
        kind: Some(Kind::Message(message)),
    }
}

/// No name has one of these: a control character, a line, one that turns the
/// text round, those nobody sees, and what joins two others.
const NOT_IN_NAMES: [&str; 11] = [
    "\0", "\n", "\r", "\t", "\u{202e}", "\u{2066}", "\u{200b}", "\u{2028}", "\u{200c}", "\u{200d}",
    "\u{feff}",
];

#[test]
fn what_names_something_has_nothing_hidden_in_it() {
    for hidden in NOT_IN_NAMES {
        let name = &format!("a{hidden}b");
        let key = Page::check(vec![node(name, Element::Row, &[])]);
        assert!(key.is_err(), "{name:?}");
        for picture in [
            Picture::Given(name.clone()),
            Picture::Packed(format!("{name}.png")),
        ] {
            assert!(!is_page(image(picture)), "{name:?}");
        }
        assert!(!is_page(Element::Icon(name.clone())), "{name:?}");
        assert!(!is_page(field_with(name)), "{name:?}");
        for (what, text) in [
            ("a message", says(name, "a", "x")),
            ("an argument", says("m", name, "x")),
        ] {
            for node in labelled(&text) {
                let found = fault(alone(node.clone()));
                let is_named = matches!(found, NodeFault::Name(named, _) if named == what);
                assert!(is_named, "{node:?}: {found}");
            }
        }
    }
}

/// Whoever writes a plugin has no other list than the one in the WIT.
#[test]
fn the_wit_lists_what_no_name_has() {
    // Git may have given the file the line ends of Windows.
    let wit = include_str!("../../wit/client.wit").replace('\r', "");
    let wit = wit.replace("\n/// ", " ");
    let (_, listed) = wit.split_once("and all of these: ").expect("a list");
    let (listed, _) = listed.split_once('.').expect("an end");
    let expected = FORBIDDEN_IN_NAMES.iter().map(|&(first, last)| {
        if first == last {
            format!("U+{first:04X}")
        } else {
            format!("U+{first:04X}-{last:04X}")
        }
    });
    // The first two are the control characters.
    let expected: Vec<_> = expected.skip(2).collect();
    assert_eq!(listed.split(", ").collect::<Vec<_>>(), expected);
}

/// What a plugin says, and what is read of it on several lines and on one.
const SAID: [(&str, &str, &str); 9] = [
    ("\u{feff}Slow elevator", "Slow elevator", "Slow elevator"),
    ("a\tb", "a b", "a b"),
    ("a\r\nb\rc\nd", "a\nb\nc\nd", "a b c d"),
    ("gnp.\u{202e}exe\u{1b}", "gnp.exe", "gnp.exe"),
    ("\u{202e}\0", "", ""),
    ("שלום\u{200f}!", "שלום\u{200f}!", "שלום\u{200f}!"),
    ("(\u{200e}2)", "(\u{200e}2)", "(\u{200e}2)"),
    ("a\u{200b}b", "a\u{200b}b", "a\u{200b}b"),
    // England.
    (ENGLAND, ENGLAND, ENGLAND),
];
const ENGLAND: &str = "\u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}";

#[test]
fn what_a_person_reads_is_mended_and_never_a_fault() {
    let node_of = |page: &Page| page.nodes()[1].clone();
    for (said, lines, line) in SAID {
        for text in [plain, |text: &str| says("m", "a", text)] {
            let [first, others @ ..] = labelled(&text(said));
            let page = allowed(alone(first));
            assert_eq!(node_of(&page).element, label(text(lines)), "{said:?}");
            let expected = labelled(&text(line));
            for (node, expected) in others.into_iter().zip(&expected[1..]) {
                let page = allowed(alone(node));
                assert_eq!(&node_of(&page), expected, "{said:?}");
                // What was read is a page, and the same one.
                assert_eq!(allowed(page.nodes().to_vec()), page, "{said:?}");
            }
        }
        let field = |value: &str| {
            Element::TextField(TextField {
                label: plain("search"),
                value: value.to_owned(),
                most: 16,
                icon: None,
                clear: false,
            })
        };
        let page = allowed(with(field(said), |_| {}));
        assert_eq!(node_of(&page).element, field(line), "{said:?}");
    }
}

#[test]
fn a_text_is_as_long_as_it_was_said() {
    let hidden = |count: usize| "\0".repeat(count);
    for text in [plain, |text: &str| says("m", "a", text)] {
        assert!(is_page(label(text(&hidden(MAX_PAGE_TEXT_CHARS)))));
        assert!(!is_page(label(text(&hidden(MAX_PAGE_TEXT_CHARS + 1)))));
    }
    let field = |count: usize| TextField {
        label: plain("search"),
        value: hidden(count),
        most: 9,
        icon: None,
        clear: false,
    };
    assert!(is_page(Element::TextField(field(9))));
    assert!(!is_page(Element::TextField(field(10))));
    counts(
        MAX_PAGE_TEXT_CHARS,
        label(plain(&hidden(MAX_PAGE_TEXT_CHARS))),
    );
}

#[test]
fn a_link_has_a_length() {
    let link = |len: usize| {
        let start = "https://example.org/";
        let url = format!("{start}{}", "x".repeat(len - start.len()));
        let (label, role) = (plain("more"), TextRole::Body);
        with(Element::Link(Link { label, url, role }), |_| {})
    };
    allowed(link(MAX_PAGE_LINK_LEN));
    assert_eq!(fault(link(MAX_PAGE_LINK_LEN + 1)), NodeFault::Link);
}

#[test]
fn a_page_names_as_many_given_pictures_as_there_are() {
    let page = |count: usize| {
        let mut nodes = wide(count + 1);
        for (index, node) in nodes[1..].iter_mut().enumerate() {
            node.element = image(Picture::Given(index.to_string()));
        }
        nodes
    };
    let most = allowed(page(MAX_PAGE_PICTURES));
    assert_eq!(most.names().given.len(), MAX_PAGE_PICTURES);
    let mut more = page(MAX_PAGE_PICTURES + 1);
    assert_eq!(refused(more.clone()), PageFault::TooManyPictures);
    // The same one again is no other.
    more[1].element = more[2].element.clone();
    allowed(more);
}
