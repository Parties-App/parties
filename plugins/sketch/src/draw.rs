//! The pages.

use crate::bindings::parties::plugin::types::Text;
use crate::bindings::parties::plugin::ui::{
    Align, Button, Element, Justify, Label, Length, Node, Style, TextRole, Weight,
};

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
}

impl Drawing {
    pub fn of(how: &str) -> Self {
        let (what, count) = how.split_once(' ').unwrap_or((how, "0"));
        let count = count.parse().expect("a number");
        match what {
            "lines" => Self::Lines(count, 0),
            "twins" => Self::Twins,
            "long" => Self::Long(count),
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
        }
    }
}

fn node(key: &str, element: Element, children: Vec<u32>) -> Node {
    Node {
        key: key.to_owned(),
        element,
        style: Style {
            width: Length::Content,
            height: Length::Content,
            gap: 4.0,
            padding: 0.0,
            align: Align::Start,
            justify: Justify::Start,
            fill: None,
            ink: None,
            border: None,
            radius: 0.0,
            shadow: false,
            opacity: 1.0,
            place: None,
            motion: None,
            entrance: None,
        },
        children,
    }
}

fn text(says: &str) -> Element {
    Element::Text(Label {
        text: Text::Plain(says.to_owned()),
        role: TextRole::Body,
        lines: 0,
    })
}

fn button(says: &str) -> Element {
    Element::Button(Button {
        label: Text::Plain(says.to_owned()),
        icon: None,
        face: None,
        weight: Weight::Primary,
        enabled: true,
    })
}
