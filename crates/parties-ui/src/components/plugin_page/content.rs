//! How much room takes what is drawn in a node, also where that is more than the node
//! has: words that do not fit into it, a switch in something narrower than that, and
//! all of it behind the padding. What lies in a node as one of its own is not meant.

use lurq::app::App;
use parties_plugin_api::page::{Button, Element, Label, Length, Shape, Style};

use super::{
    letters::Letters,
    look::role,
    node::{ICON, face_size, square},
    progress::RING,
    shown::Seen,
    words::first_lines,
};
use crate::{
    components::{slider::SLIDER, switch::SWITCH},
    theme::TextRole,
};

/// No symbol of a control is larger, nor what stands between two things in it.
const SIGN: f32 = 16.0;
const GAP: f32 = 14.0;
/// The client's own padding, where a control has one: no side of any is wider.
const PADDING: f32 = 14.0;

/// What a node has in it, with the padding around it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Content {
    width: f32,
    height: f32,
    lines: Option<Lines>,
}

/// Words that go on in another line where one has no more room.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lines {
    /// All of them together in one.
    long: f32,
    /// How many begin whatever room there is, and how many there are at most.
    least: f32,
    most: f32,
    high: f32,
    padding: (f32, f32),
}

/// What it is reckoned by.
#[derive(Clone, Copy)]
pub(super) struct Inked<'a> {
    pub app: &'a App,
    pub seen: &'a Seen,
    pub letters: Letters,
    /// The least side of what is pressed, where it is laid out.
    pub pressed: f32,
}

impl Content {
    pub fn of(inked: Inked<'_>) -> Self {
        let node = inked.seen.node();
        let style = &node.style;
        let text = inked.seen.text();
        let line = |role| inked.letters.size_of(inked.app, role, text).height;
        let gap = style.gap.max(GAP);
        let (width, height) = match &node.element {
            Element::Text(label) => return inked.words(label, text),
            Element::Clock(clock) => (0.0, line(role(clock.role))),
            Element::Icon(_) => (square(node, ICON), square(node, ICON)),
            Element::Avatar(_) => (face_size(node), face_size(node)),
            Element::Button(button) => (sign_of(button, gap), line(TextRole::Label).max(SIGN)),
            Element::Link(link) => (gap + SIGN, line(role(link.role)).max(SIGN)),
            Element::TextField(_) => (
                2.0 * (gap + SIGN) + inked.pressed,
                line(TextRole::Body).max(SIGN).max(inked.pressed),
            ),
            Element::Slider(_) => (SLIDER, SLIDER.max(inked.pressed)),
            Element::Toggle(_) => (gap + SWITCH.0, line(TextRole::Label).max(SWITCH.1)),
            Element::Progress(progress) if progress.shape == Shape::Ring => {
                let side = ring_side(style);
                (side, side)
            }
            // As large as the room there is, behind the padding.
            Element::Image(_) | Element::Progress(_) | Element::Divider => (0.0, 0.0),
            Element::Row
            | Element::Column
            | Element::Stack
            | Element::Scroll(_)
            | Element::Scene(_) => return Self::default(),
        };
        let has_padding = matches!(node.element, Element::Button(_) | Element::TextField(_));
        let (wide, high) = padding(style, has_padding);
        Self {
            width: width + wide,
            height: height + high,
            lines: None,
        }
    }

    /// How wide and high all of it is in a node of these sides, which it may leave at
    /// every side by what it is larger.
    pub fn sides(&self, (width, height): (f32, f32)) -> (f32, f32) {
        let lines = self.lines.map_or((0.0, 0.0), |lines| lines.sides(width));
        (
            width.max(self.width).max(lines.0),
            height.max(self.height).max(lines.1),
        )
    }
}

impl Inked<'_> {
    fn words(&self, label: &Label, text: &str) -> Content {
        let style = &self.seen.node().style;
        let text = first_lines(text, label.lines.max(1).into());
        let text = if label.lines == 0 {
            self.seen.text()
        } else {
            &*text
        };
        let sizes = text.split('\n').map(|line| {
            let size = self.letters.size_of(self.app, role(label.role), line);
            (size.width, size.height)
        });
        let (mut long, mut least, mut high) = (0.0, 0.0, 0.0_f32);
        for (width, height) in sizes {
            (long, least, high) = (long + width, least + 1.0, high.max(height));
        }
        let most = match label.lines {
            // None is without a character of its own.
            0 => text.chars().count() as f32 + 1.0,
            lines => lines.into(),
        };
        let padding = padding(style, false);
        Content {
            // Where not even one letter has room it is drawn all the same.
            width: padding.0 + long.min(2.0 * high),
            height: 0.0,
            lines: Some(Lines {
                long,
                least,
                most,
                high,
                padding,
            }),
        }
    }
}

/// With less room than that the toolkit breaks no line.
const ROOM: f32 = 1.0;

impl Lines {
    fn sides(&self, width: f32) -> (f32, f32) {
        let room = width - self.padding.0;
        let count = if self.long <= room {
            self.least
        } else {
            // Of two lines after each other both together are longer than the room: the
            // first word of the next had none in the one before.
            (2.0 * self.long / room.max(ROOM)).ceil() + self.least
        };
        let wide = if room < ROOM { self.long } else { 0.0 };
        let high = count.min(self.most) * self.high;
        (wide + self.padding.0, high + self.padding.1)
    }
}

/// As far as its node says it. What has a share of something lies within that.
fn ring_side(style: &Style) -> f32 {
    let sides = [style.width, style.height].map(|side| match side {
        Length::Pixels(pixels) => pixels,
        Length::Content => RING,
        Length::Share(_) => 0.0,
    });
    sides[0].min(sides[1])
}

fn sign_of(button: &Button, gap: f32) -> f32 {
    if button.icon.is_some() {
        gap + SIGN
    } else {
        0.0
    }
}

/// How much of the sides the padding takes.
fn padding(style: &Style, has_own: bool) -> (f32, f32) {
    let sides = style.padding;
    let own = if has_own { 2.0 * PADDING } else { 0.0 };
    let wide = sides.left + sides.right;
    (wide.max(own), sides.top + sides.bottom)
}
