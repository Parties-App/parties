//! The pages.

use crate::bindings::parties::plugin::types::Text;
use crate::bindings::parties::plugin::ui::{
    Align, Button, Color, Curve, Element, Entrance, Fill, Justify, Label, Length, Link, Motion,
    Node, Picture, Place, Size, Style, TextAlign, TextField, TextRole, Toggle, Weight,
};
use crate::list::List;

/// What the next page is.
#[derive(Default)]
pub enum Drawing {
    /// The greeting.
    #[default]
    Greeting,
    /// So many lines of text, the first of which counts the pages.
    Lines(u32, u32),
    /// Two things with one key.
    Twins,
    /// So many texts of 1,000 bytes.
    Long(u32),
    /// What it was answered, and what these words name: `packed:` and `given:`
    /// a picture, `member:` somebody, `link:` a page of the web, `toggle:` a
    /// switch that is off and stays so, `field:` a field that is always empty.
    /// Each is the key of its node.
    Table(Vec<String>),
    /// Rows with these keys, which can be moved.
    List(List),
    /// A card on a table, with its middle so far from the left. It is dealt from
    /// above, and goes where the next page has it.
    Card(f32),
}

impl Drawing {
    pub fn of(how: &str) -> Self {
        if let Some(words) = how.strip_prefix("table ") {
            return Self::Table(words.split(' ').map(str::to_owned).collect());
        }
        if let Some(rows) = how.strip_prefix("list ") {
            return Self::List(List::of(rows));
        }
        let (what, count) = how.split_once(' ').unwrap_or((how, "0"));
        let count = count.parse().expect("a number");
        match what {
            "lines" => Self::Lines(count, 0),
            "twins" => Self::Twins,
            "long" => Self::Long(count),
            "card" => Self::Card(count as f32),
            _ => Self::Greeting,
        }
    }

    pub fn page(&mut self, name: &str, answer: &str) -> Vec<Node> {
        match self {
            Self::Greeting => {
                let mut nodes = vec![
                    node("root", Element::Column, vec![1, 2]),
                    node("hello", text(&format!("Hello {name}")), Vec::new()),
                    node("press", button("Press"), Vec::new()),
                ];
                if !answer.is_empty() {
                    nodes[0].children.push(3);
                    nodes.push(node("answer", text(answer), Vec::new()));
                }
                nodes
            }
            Self::Lines(count, pages) => {
                *pages += 1;
                let lines = (1..*count).map(|line| {
                    let says = if line == 1 { *pages } else { line };
                    let says = text(&format!("line {says}"));
                    node(&line.to_string(), says, Vec::new())
                });
                let root = node("root", Element::Column, (1..*count).collect());
                [root].into_iter().chain(lines).collect()
            }
            Self::Twins => vec![
                node("root", Element::Column, vec![1, 2]),
                node("twin", Element::Divider, Vec::new()),
                node("twin", Element::Divider, Vec::new()),
            ],
            Self::Long(count) => {
                let says = "x".repeat(1000);
                let lines =
                    (1..=*count).map(|line| node(&line.to_string(), text(&says), Vec::new()));
                let root = node("root", Element::Column, (1..=*count).collect());
                [root].into_iter().chain(lines).collect()
            }
            Self::Table(words) => {
                let named = words.iter().map(|word| node(word, named(word), Vec::new()));
                let children = (1..=words.len() as u32 + 1).collect();
                let root = node("root", Element::Column, children);
                let answer = node("answer", text(answer), Vec::new());
                [root, answer].into_iter().chain(named).collect()
            }
            Self::List(list) => list.page(answer),
            Self::Card(x) => table(*x, answer),
        }
    }
}

/// A scene of 400 by 300 with the card and what it was answered.
fn table(x: f32, answer: &str) -> Vec<Node> {
    let size = Size {
        width: 400.0,
        height: 300.0,
    };
    let mut table = node("table", Element::Scene(size), vec![1, 2]);
    table.style.width = Length::Share(1.0);
    table.style.height = Length::Share(1.0);
    let place = |x: f32, y: f32| Place {
        x,
        y,
        degrees: 0.0,
        scale: 1.0,
        above: 0,
    };
    let mut card = node("card", button("Card"), Vec::new());
    card.style.width = Length::Pixels(60.0);
    card.style.height = Length::Pixels(80.0);
    card.style.fill = Some(Fill::Solid(Color::Rgba((1, 2, 3, 255))));
    card.style.place = Some(place(x, 150.0));
    card.style.motion = Some(Motion {
        ms: 400,
        delay_ms: 0,
        curve: Curve::Linear,
    });
    card.style.entrance = Some(Entrance {
        place: Some(place(200.0, 50.0)),
        opacity: 0.0,
    });
    let mut said = node("answer", text(answer), Vec::new());
    said.style.place = Some(place(200.0, 280.0));
    vec![table, card, said]
}

fn named(word: &str) -> Element {
    let (kind, name) = word.split_once(':').expect("a kind and a name");
    match kind {
        "packed" => image(Picture::Packed(name.to_owned())),
        "given" => image(Picture::Given(name.to_owned())),
        "member" => Element::Avatar(name.parse().expect("a number")),
        "link" => Element::Link(Link {
            label: Text::Plain("A link".to_owned()),
            url: name.to_owned(),
            role: TextRole::Body,
        }),
        "toggle" => Element::Toggle(Toggle {
            label: Text::Plain(name.to_owned()),
            on: false,
            enabled: true,
        }),
        "field" => Element::TextField(TextField {
            label: Text::Plain(name.to_owned()),
            value: String::new(),
            most: 100,
            icon: None,
            clear: false,
        }),
        _ => button(name),
    }
}

fn image(picture: Picture) -> Element {
    Element::Image(picture)
}

pub fn node(key: &str, element: Element, children: Vec<u32>) -> Node {
    Node {
        key: key.to_owned(),
        name: None,
        element,
        style: Style {
            width: Length::Content,
            height: Length::Content,
            gap: 4.0,
            padding: (0.0, 0.0, 0.0, 0.0),
            align: Align::Start,
            justify: Justify::Start,
            fill: None,
            ink: None,
            border: None,
            radius: 0.0,
            shadow: None,
            opacity: 1.0,
            place: None,
            motion: None,
            entrance: None,
        },
        children,
    }
}

fn text(says: &str) -> Element {
    label(says, TextRole::Body, TextAlign::Start, false)
}

pub fn label(says: &str, role: TextRole, align: TextAlign, said: bool) -> Element {
    Element::Text(Label {
        text: Text::Plain(says.to_owned()),
        role,
        lines: 0,
        align,
        said,
    })
}

fn button(says: &str) -> Element {
    Element::Button(Button {
        label: Text::Plain(says.to_owned()),
        icon: None,
        face: None,
        bare: false,
        weight: Weight::Primary,
        enabled: true,
    })
}
