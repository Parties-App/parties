//! The pages a client part of a plugin draws: `parties_plugin_api::page`.
//!
//! They come out of WebAssembly as values and not as bytes, so the harness has
//! a small form of its own for them: every byte is a choice or a number, and
//! what is missing at the end is zero.

use core::mem::discriminant;

use parties_plugin_api::page::{
    Action, Align, Axis, Button, Changed, Clock, Color, Difference, Element, Entrance, Fill,
    Justify, Label, Length, Link, Moved, New, Node, Page, PageFault, Picture, Placement, Progress,
    ProgressValue, Scroll, Shadow, Shape as Look, Sides, Size, Slider, Spot, Style, Text,
    TextAlign, TextField, TextRole, ThemeColor, Timed, Toggle, Weight,
};
use parties_proto::v2::plugin_argument::Value;
use parties_proto::v2::plugin_text::Kind;
use parties_proto::v2::{PluginArgument, PluginMessage, PluginMoment};

use crate::alloc::bounded;
use crate::{Reached, Shape, Target};

/// The harnesses of this module.
pub const TARGETS: &[Target] = &[Target {
    name: "plugin_drawing",
    run: plugin_drawing,
    shape: Shape::Bytes,
    max_len: 4096,
    inputs: 20_000,
    words: &[
        b"\x07a.png\0",
        b"\x14https://example.org/",
        b"\x05heart",
        b"\xff\0\0\xc0\x7f",
        b"\xff\0\0\x80\x7f",
    ],
}];

/// What the check and the difference may hold for each node beside it: its
/// key in two sets, its places, and a copy of it in a new page.
const HELD_FOR_A_NODE: usize = 4 * size_of::<Node>();

/// In the place of the number of nodes: a difference to the page that is shown
/// follows, as somebody makes one up.
const A_DIFFERENCE: u8 = 254;

/// What became of a page or a difference.
fn outcome(checked: &Result<Page, PageFault>) -> Reached {
    match checked {
        Ok(_) => Reached::at("a page"),
        Err(PageFault::Node { fault, .. }) => Reached::at(discriminant(fault)),
        Err(PageFault::Unfit(why)) => Reached::at(why),
        Err(fault) => Reached::at(discriminant(fault)),
    }
}

/// Pages one after another, each of which makes a difference to the last one
/// that was right, and between them differences that nobody found.
fn plugin_drawing(data: &[u8]) -> Reached {
    let mut bytes = Bytes(data);
    let mut shown = Page::default();
    let mut reached = Vec::new();
    while !bytes.0.is_empty() {
        if bytes.0[0] == A_DIFFERENCE {
            bytes.byte();
            let difference = bytes.difference(&shown);
            let nodes = shown.nodes().len() + difference.new.len();
            let most = 64 * 1024 + 16 * data.len() + 2 * nodes * HELD_FOR_A_NODE;
            let applied = bounded(most, || shown.apply(difference));
            reached.push(outcome(&applied));
            if let Ok(page) = applied {
                let again = Page::check(page.nodes().to_vec());
                assert_eq!(again.as_ref(), Ok(&page), "a page keeps the rules");
                shown = page;
            }
            continue;
        }
        let nodes = bytes.page();
        let most = 64 * 1024 + 8 * data.len() + nodes.len() * HELD_FOR_A_NODE;
        let checked = bounded(most, || Page::check(nodes));
        reached.push(outcome(&checked));
        let Ok(page) = checked else {
            continue;
        };
        let again = Page::check(page.nodes().to_vec());
        assert_eq!(again.as_ref(), Ok(&page), "a page that was checked");
        let difference = Difference::between(&shown, &page);
        assert_eq!(difference.is_empty(), shown == page);
        reached.push(Reached::at((
            page.said_after(Some(&shown)).count().min(3),
            difference.gone.len().min(3),
            difference.new.len().min(3),
            difference.moved.len().min(3),
            difference.changed.len().min(3),
        )));
        move_everything(&page);
        // Of a page it was not made for it makes a fault or one that keeps
        // every rule.
        if let Ok(other) = page.apply(difference.clone()) {
            Page::check(other.nodes().to_vec()).expect("a page keeps the rules");
        }
        assert_eq!(shown.apply(difference).as_ref(), Ok(&page));
        shown = page;
    }
    Reached::at(reached.iter().map(|place| place.0).collect::<Vec<_>>())
}

/// Every row before the first one of its list, to the end of it, before itself
/// and before what is on no page.
fn move_everything(page: &Page) {
    let nodes = page.nodes();
    for list in nodes {
        let movable = matches!(list.element, Element::Scroll(Scroll { movable: true, .. }));
        let keys: Vec<_> = (list.children.iter())
            .map(|child| nodes[*child as usize].key.as_str())
            .collect();
        for key in &keys {
            let is_moved = |before: Option<&str>| {
                let action = Action::MovedTo((*key).to_owned(), before.map(str::to_owned));
                page.takes(&action)
            };
            assert_eq!(is_moved(None), movable, "to the end");
            let is_first = *key == keys[0];
            assert_eq!(
                is_moved(Some(keys[0])),
                movable && !is_first,
                "to the front"
            );
            assert!(!is_moved(Some(key)) && !is_moved(Some("\u{202e}")));
        }
    }
}

/// What is left of the input.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn byte(&mut self) -> u8 {
        let Some((byte, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        *byte
    }

    fn is(&mut self) -> bool {
        self.byte() & 1 == 1
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[usize::from(self.byte()) % all.len()]
    }

    fn maybe<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> Option<T> {
        self.is().then(|| read(self))
    }

    fn string(&mut self) -> String {
        let len = usize::from(self.byte()).min(self.0.len());
        let (text, rest) = self.0.split_at(len);
        self.0 = rest;
        String::from_utf8_lossy(text).into_owned()
    }

    /// Mostly a small one, and behind 255 any there is.
    fn number(&mut self) -> f32 {
        match self.byte() {
            255 => f32::from_le_bytes([self.byte(), self.byte(), self.byte(), self.byte()]),
            small => f32::from(small) / 4.0,
        }
    }

    fn page(&mut self) -> Vec<Node> {
        let count = usize::from(self.byte());
        // One that is too large costs only a few bytes.
        let count = if count == 255 { 2001 } else { count };
        (0..count).map(|_| self.node()).collect()
    }

    /// One of a page, or behind it any there is.
    fn key(&mut self, page: &Page) -> String {
        let node = page.nodes().get(usize::from(self.byte()));
        node.map_or_else(|| self.string(), |node| node.key.clone())
    }

    fn spot(&mut self, page: &Page) -> Spot {
        Spot {
            parent: self.maybe(|bytes| bytes.key(page)),
            index: self.byte().into(),
        }
    }

    /// Mostly a few, and for 255 more than most pages have.
    fn some<T>(&mut self, mut read: impl FnMut(&mut Self) -> T) -> Vec<T> {
        let count = match self.byte() {
            255 => 255,
            few => few % 8,
        };
        (0..count).map(|_| read(self)).collect()
    }

    fn difference(&mut self, page: &Page) -> Difference {
        Difference {
            gone: self.some(|bytes| bytes.key(page)),
            new: self.some(|bytes| New {
                key: bytes.string(),
                spot: bytes.spot(page),
                name: bytes.maybe(Self::text),
                element: bytes.element(),
                style: bytes.maybe(Self::style).unwrap_or_default(),
            }),
            moved: self.some(|bytes| Moved {
                key: bytes.key(page),
                spot: bytes.spot(page),
            }),
            changed: self.some(|bytes| Changed {
                key: bytes.key(page),
                name: bytes.maybe(|bytes| bytes.maybe(Self::text)),
                element: bytes.maybe(Self::element),
                style: bytes.maybe(Self::style),
            }),
        }
    }

    fn node(&mut self) -> Node {
        Node {
            key: self.string(),
            name: self.maybe(Self::text),
            element: self.element(),
            style: self.maybe(Self::style).unwrap_or_default(),
            children: (0..self.byte()).map(|_| self.byte().into()).collect(),
        }
    }

    fn text(&mut self) -> Text {
        let kind = match self.byte() % 4 {
            0 => None,
            1 => Some(Kind::Message(PluginMessage {
                id: self.string(),
                arguments: (0..self.byte()).map(|_| self.argument()).collect(),
            })),
            _ => Some(Kind::Plain(self.string())),
        };
        Text { kind }
    }

    fn argument(&mut self) -> PluginArgument {
        let name = self.string();
        let value = match self.byte() % 5 {
            0 => None,
            1 => Some(Value::Text(self.string())),
            2 => Some(Value::Number(self.number().into())),
            4 => Some(Value::Moment(PluginMoment {
                at_ms: self.moment(),
                part: self.byte().into(),
            })),
            _ => Some(Value::MemberId(self.byte().into())),
        };
        PluginArgument { name, value }
    }

    /// Mostly an early one, and behind 255 any there is.
    fn moment(&mut self) -> u64 {
        match self.byte() {
            255 => u64::from_le_bytes(core::array::from_fn(|_| self.byte())),
            early => early.into(),
        }
    }

    fn timed(&mut self) -> Timed {
        Timed {
            start_ms: self.byte().into(),
            end_ms: self.byte().into(),
            paused_at_ms: self.maybe(|bytes| bytes.byte().into()),
        }
    }

    fn picture(&mut self) -> Picture {
        if self.is() {
            Picture::Packed(self.string())
        } else {
            Picture::Given(self.string())
        }
    }

    fn role(&mut self) -> TextRole {
        self.one_of(&[
            TextRole::Title,
            TextRole::Body,
            TextRole::Number,
            TextRole::Label,
            TextRole::Detail,
            TextRole::Strong,
        ])
    }

    fn element(&mut self) -> Element {
        match self.byte() % 17 {
            0 => Element::Column,
            1 => Element::Row,
            2 => Element::Stack,
            3 => Element::Scene(Size {
                width: self.number(),
                height: self.number(),
            }),
            4 => Element::Scroll(Scroll {
                axis: self.one_of(&[Axis::Vertical, Axis::Horizontal]),
                movable: self.is(),
            }),
            5 => Element::Text(Label {
                text: self.text(),
                role: self.role(),
                lines: self.byte(),
                align: self.one_of(&[TextAlign::Start, TextAlign::Center, TextAlign::End]),
                said: self.is(),
            }),
            6 => Element::Image(self.picture()),
            7 => Element::Icon(self.string()),
            8 => Element::Avatar(self.byte().into()),
            9 => Element::Button(Button {
                label: self.text(),
                icon: self.maybe(Self::string),
                face: self.maybe(Self::picture),
                bare: self.is(),
                weight: self.one_of(&[Weight::Normal, Weight::Danger]),
                enabled: self.is(),
            }),
            10 => Element::TextField(TextField {
                label: self.text(),
                value: self.string(),
                most: u16::from_le_bytes([self.byte(), self.byte()]),
                icon: self.maybe(Self::string),
                clear: self.is(),
            }),
            11 => Element::Slider(Slider {
                label: self.text(),
                value: self.number(),
                least: self.number(),
                most: self.number(),
                step: self.number(),
                enabled: self.is(),
            }),
            12 => Element::Toggle(Toggle {
                label: self.text(),
                on: self.is(),
                enabled: self.is(),
            }),
            13 => Element::Progress(Progress {
                label: self.text(),
                shape: self.one_of(&[Look::Bar, Look::Ring]),
                value: match self.byte() % 3 {
                    0 => ProgressValue::Fixed(self.number()),
                    1 => ProgressValue::Timed(self.timed()),
                    _ => ProgressValue::Left(self.timed()),
                },
            }),
            14 => Element::Clock(Clock {
                target_ms: self.byte().into(),
                up: self.is(),
                role: self.role(),
            }),
            15 => Element::Link(Link {
                label: self.text(),
                url: self.string(),
                role: self.role(),
            }),
            _ => Element::Divider,
        }
    }

    fn color(&mut self) -> Color {
        self.one_of(&[
            Color::Theme(ThemeColor::Ink),
            Color::Theme(ThemeColor::Accent),
            Color::Rgba([1, 2, 3, 4]),
        ])
    }

    fn fill(&mut self) -> Fill {
        match self.byte() % 3 {
            0 => Fill::Solid(self.color()),
            1 => Fill::Linear {
                degrees: self.number(),
                from: self.color(),
                to: self.color(),
            },
            _ => Fill::Radial {
                from: self.color(),
                to: self.color(),
            },
        }
    }

    fn length(&mut self) -> Length {
        match self.byte() % 3 {
            0 => Length::Content,
            1 => Length::Share(self.number()),
            _ => Length::Pixels(self.number()),
        }
    }

    fn placement(&mut self) -> Placement {
        Placement {
            x: self.number(),
            y: self.number(),
            degrees: self.number(),
            scale: self.number(),
            above: self.byte().into(),
        }
    }

    fn style(&mut self) -> Style {
        Style {
            width: self.length(),
            height: self.length(),
            gap: self.number(),
            padding: Sides {
                top: self.number(),
                right: self.number(),
                bottom: self.number(),
                left: self.number(),
            },
            align: self.one_of(&[Align::Start, Align::Stretch]),
            justify: self.one_of(&[Justify::Start, Justify::Between]),
            fill: self.maybe(Self::fill),
            ink: self.maybe(Self::color),
            border: self.maybe(Self::color),
            radius: self.number(),
            shadow: self.maybe(|bytes| bytes.one_of(&[Shadow::Small, Shadow::Large])),
            opacity: self.number(),
            place: self.maybe(Self::placement),
            motion: None,
            entrance: self.maybe(|bytes| Entrance {
                place: bytes.maybe(Self::placement),
                opacity: bytes.number(),
            }),
        }
    }
}
