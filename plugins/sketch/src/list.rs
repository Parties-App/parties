//! A page with a list whose rows can be moved, and beside it the rest of what a
//! player of music needs: a field to search in, a cover with a name, and a line
//! that is read out when it changes.

use crate::bindings::parties::plugin::types::{
    Argument, ArgumentValue, Message, Moment, MomentPart, Text,
};
use crate::bindings::parties::plugin::ui::{
    Axis, Button, Clock, Element, Link, Node, Picture, Scroll, TextAlign, TextField, TextRole,
    Weight,
};
use crate::draw::{label, node};

/// The keys of the rows, in their order.
pub struct List(Vec<String>);

impl List {
    pub fn of(rows: &str) -> Self {
        Self(rows.split(' ').map(str::to_owned).collect())
    }

    /// The user wants this row before that one, or at the end. Either may be
    /// gone since: what is not there is not moved, and before what is not there
    /// is the end.
    pub fn move_to(&mut self, key: &str, before: Option<&str>) {
        let rows = &mut self.0;
        if let Some(now) = rows.iter().position(|row| row == key) {
            let row = rows.remove(now);
            let place = before.and_then(|before| rows.iter().position(|row| row == before));
            rows.insert(place.unwrap_or(rows.len()), row);
        }
    }

    pub fn page(&self, says: &str) -> Vec<Node> {
        let mut root = node("root", Element::Column, vec![1, 2, 3, 4, 5, 6, 7]);
        root.style.padding = (8.0, 12.0, 16.0, 20.0);
        let search = Element::TextField(TextField {
            label: Text::Plain("Search".to_owned()),
            value: String::new(),
            most: 100,
            icon: Some("search".to_owned()),
            clear: true,
        });
        let mut cover = node(
            "cover",
            Element::Image(Picture::Packed("cover.png".to_owned())),
            Vec::new(),
        );
        cover.name = Some(Text::Plain("A cover".to_owned()));
        let since = Argument {
            name: "since".to_owned(),
            value: ArgumentValue::Moment(Moment {
                at_ms: 1_800_000_000_000,
                part: MomentPart::DayAndTime,
            }),
        };
        let skip = Element::Button(Button {
            label: Text::Message(Message {
                id: "skip".to_owned(),
                arguments: vec![since],
            }),
            icon: Some("next".to_owned()),
            face: None,
            bare: true,
            weight: Weight::Quiet,
            enabled: true,
        });
        let left = Element::Clock(Clock {
            target_ms: 0,
            up: true,
            role: TextRole::Strong,
        });
        let link = Element::Link(Link {
            label: Text::Plain("SoundCloud".to_owned()),
            url: "https://soundcloud.com".to_owned(),
            role: TextRole::Caption,
        });
        let queue = Element::Scroll(Scroll {
            axis: Axis::Vertical,
            movable: true,
        });
        let first = 8;
        let rows = (0..).map(|row| first + 3 * row).take(self.0.len());
        let news = label(says, TextRole::Body, TextAlign::Center, true);
        let mut nodes = vec![
            root,
            node("news", news, Vec::new()),
            node("search", search, Vec::new()),
            cover,
            node("left", left, Vec::new()),
            node("skip", skip, Vec::new()),
            node("link", link, Vec::new()),
            node("queue", queue, rows.clone().collect()),
        ];
        for ((key, row), place) in self.0.iter().zip(rows).zip(1..) {
            let place = format!("place {place}");
            let place = label(&place, TextRole::Detail, TextAlign::End, false);
            let mut whole = node(key, Element::Column, vec![row + 1, row + 2]);
            whole.name = Some(Text::Plain(format!("Song {key}")));
            nodes.extend([
                whole,
                node(
                    &format!("{key} name"),
                    label(key, TextRole::Label, TextAlign::Start, false),
                    Vec::new(),
                ),
                node(&format!("{key} place"), place, Vec::new()),
            ]);
        }
        nodes
    }
}
