//! Pages as plugins make them, made here: what the pictures of a page show, and
//! what its tests are written with. No plugin runs for them.

pub mod hostile;
pub mod many;
pub mod moving;
mod music;
mod poker;
pub mod table;

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};

use parties_plugin_api::{
    Spent,
    page::{
        Action, Axis, Button, Clock, Color, Curve, Element, Entrance, Fill, Label, Length, Link,
        Motion, Node, Page, Picture, Placement, Progress, Scroll, Size, Slider, Style, Text,
        TextAlign, TextField, TextRole, ThemeColor, Toggle, Weight,
    },
};
use parties_proto::{
    bytes::Bytes,
    v2::{PluginMessage, plugin_text::Kind},
};

pub use self::{music::music_queue, poker::poker_session};
use crate::{
    components::plugin_page::{PageBoard, PageGiven, PagePerson, PageTexts, PageTurns},
    model::Avatar,
};

/// The time of the party in every fixture: 20:21:00 of a day in 2026.
pub const PARTY_MS: u64 = 1_798_748_460_000;

/// The corner of a scene, neither turned nor larger.
const HERE: Placement = Placement {
    x: 0.0,
    y: 0.0,
    degrees: 0.0,
    scale: 1.0,
    above: 0,
};

/// One thing of a page with what lies in it. A page is a list of them; this is
/// the tree it is made from.
pub struct Thing {
    node: Node,
    within: Vec<Self>,
}

impl Thing {
    pub fn new(key: impl Into<String>, element: Element) -> Self {
        Self {
            node: Node {
                key: key.into(),
                name: None,
                element,
                style: Style::default(),
                children: Vec::new(),
            },
            within: Vec::new(),
        }
    }

    pub fn row(key: impl Into<String>) -> Self {
        Self::new(key, Element::Row)
    }

    pub fn column(key: impl Into<String>) -> Self {
        Self::new(key, Element::Column)
    }

    pub fn stack(key: impl Into<String>) -> Self {
        Self::new(key, Element::Stack)
    }

    /// What has places for what lies in it: see [`Self::at`].
    pub fn scene(key: impl Into<String>, width: f32, height: f32) -> Self {
        Self::new(key, Element::Scene(Size { width, height }))
    }

    /// What scrolls up and down.
    pub fn scroll(key: impl Into<String>) -> Self {
        let scroll = Scroll {
            axis: Axis::Vertical,
            movable: false,
        };
        Self::new(key, Element::Scroll(scroll))
    }

    /// One line.
    pub fn line(key: impl Into<String>, role: TextRole, text: &str) -> Self {
        Self::words(key, role, 1, plain(text))
    }

    /// As many lines as there are; 0 for as many as it needs.
    pub fn words(key: impl Into<String>, role: TextRole, lines: u8, text: Text) -> Self {
        let label = Label {
            text,
            role,
            lines,
            align: TextAlign::Start,
            said: false,
        };
        Self::new(key, Element::Text(label))
    }

    pub fn icon(key: impl Into<String>, name: &str) -> Self {
        Self::new(key, Element::Icon(name.to_owned()))
    }

    pub fn image(key: impl Into<String>, name: &str) -> Self {
        Self::new(key, Element::Image(Picture::Packed(name.to_owned())))
    }

    pub fn avatar(key: impl Into<String>, member: u64, size: f32) -> Self {
        Self::new(key, Element::Avatar(member)).sized(size, size)
    }

    pub fn button(key: impl Into<String>, weight: Weight, label: &str) -> Self {
        Self::pressed(key, button(weight, label))
    }

    pub fn pressed(key: impl Into<String>, button: Button) -> Self {
        Self::new(key, Element::Button(button))
    }

    /// The button of a symbol alone.
    pub fn sign(key: impl Into<String>, icon: &str, label: &str) -> Self {
        let button = Button {
            icon: Some(icon.to_owned()),
            bare: true,
            ..button(Weight::Quiet, label)
        };
        Self::pressed(key, button)
    }

    pub fn link(key: impl Into<String>, role: TextRole, label: &str, url: &str) -> Self {
        let link = Link {
            label: plain(label),
            url: url.to_owned(),
            role,
        };
        Self::new(key, Element::Link(link))
    }

    pub fn progress(key: impl Into<String>, progress: Progress) -> Self {
        Self::new(key, Element::Progress(progress))
    }

    /// A field that takes 200 characters.
    pub fn field(key: impl Into<String>, label: &str, value: &str) -> Self {
        let field = TextField {
            label: plain(label),
            value: value.to_owned(),
            most: 200,
            icon: None,
            clear: false,
        };
        Self::new(key, Element::TextField(field))
    }

    /// One that stands at `value` of `[least, most, step]`.
    pub fn slider(key: impl Into<String>, label: &str, value: f32, places: [f32; 3]) -> Self {
        let [least, most, step] = places;
        let slider = Slider {
            label: plain(label),
            value,
            least,
            most,
            step,
            enabled: true,
        };
        Self::new(key, Element::Slider(slider))
    }

    pub fn toggle(key: impl Into<String>, label: &str, on: bool) -> Self {
        let toggle = Toggle {
            label: plain(label),
            on,
            enabled: true,
        };
        Self::new(key, Element::Toggle(toggle))
    }

    pub fn clock(key: impl Into<String>, role: TextRole, target_ms: u64, up: bool) -> Self {
        let clock = Clock {
            target_ms,
            up,
            role,
        };
        Self::new(key, Element::Clock(clock))
    }

    #[must_use]
    pub fn holding(mut self, within: impl IntoIterator<Item = Self>) -> Self {
        self.within.extend(within);
        self
    }

    #[must_use]
    pub fn named(mut self, name: &str) -> Self {
        self.node.name = Some(plain(name));
        self
    }

    #[must_use]
    pub fn styled(mut self, change: impl FnOnce(&mut Style)) -> Self {
        change(&mut self.node.style);
        self
    }

    #[must_use]
    pub fn changed(mut self, change: impl FnOnce(&mut Element)) -> Self {
        change(&mut self.node.element);
        self
    }

    #[must_use]
    pub fn wide(self, width: f32) -> Self {
        self.styled(|style| style.width = Length::Pixels(width))
    }

    #[must_use]
    pub fn high(self, height: f32) -> Self {
        self.styled(|style| style.height = Length::Pixels(height))
    }

    #[must_use]
    pub fn sized(self, width: f32, height: f32) -> Self {
        self.wide(width).high(height)
    }

    /// As wide as there is room, or an equal part of it.
    #[must_use]
    pub fn filling(self) -> Self {
        self.styled(|style| style.width = Length::Share(1.0))
    }

    /// The same from top to bottom.
    #[must_use]
    pub fn reaching(self) -> Self {
        self.styled(|style| style.height = Length::Share(1.0))
    }

    /// In a scene, with its middle there.
    #[must_use]
    pub fn at(self, x: f32, y: f32) -> Self {
        self.placed(|place| (place.x, place.y) = (x, y))
    }

    /// The place it has in a scene is another one: turned, larger, above others.
    #[must_use]
    pub fn placed(self, change: impl FnOnce(&mut Placement)) -> Self {
        self.styled(|style| change(style.place.get_or_insert(HERE)))
    }

    /// It goes to another place in so many milliseconds.
    #[must_use]
    pub fn moving(self, ms: u16) -> Self {
        self.goes(Motion {
            ms,
            delay_ms: 0,
            curve: Curve::Linear,
        })
    }

    #[must_use]
    pub fn goes(self, motion: Motion) -> Self {
        self.styled(|style| style.motion = Some(motion))
    }

    /// New in a scene it comes from there, and is seen so much there.
    #[must_use]
    pub fn from(self, (x, y): (f32, f32), opacity: f32) -> Self {
        let place = Some(Placement { x, y, ..HERE });
        self.styled(|style| style.entrance = Some(Entrance { place, opacity }))
    }

    /// Filled with a colour of its own, by which it is found among all that is drawn.
    #[must_use]
    pub fn painted(self, rgb: [u8; 3]) -> Self {
        let [r, g, b] = rgb;
        let fill = Fill::Solid(Color::Rgba([r, g, b, 255]));
        self.styled(|style| style.fill = Some(fill))
    }

    #[must_use]
    pub fn gap(self, gap: f32) -> Self {
        self.styled(|style| style.gap = gap)
    }

    #[must_use]
    pub fn ink(self, ink: ThemeColor) -> Self {
        self.styled(|style| style.ink = Some(Color::Theme(ink)))
    }

    #[must_use]
    pub fn filled(self, fill: ThemeColor) -> Self {
        self.styled(|style| style.fill = Some(Fill::Solid(Color::Theme(fill))))
    }

    /// The page this is the root of.
    ///
    /// # Panics
    ///
    /// When it breaks a rule: what is made here is meant to keep them.
    pub fn page(self) -> Arc<Page> {
        let mut nodes = Vec::new();
        self.lay(&mut nodes);
        Arc::new(Page::check(nodes).expect("a page that keeps the rules"))
    }

    fn lay(self, nodes: &mut Vec<Node>) {
        let at = nodes.len();
        nodes.push(self.node);
        for thing in self.within {
            let child = u32::try_from(nodes.len()).expect("a page has few nodes");
            nodes[at].children.push(child);
            thing.lay(nodes);
        }
    }
}

pub fn button(weight: Weight, label: &str) -> Button {
    Button {
        label: plain(label),
        icon: None,
        face: None,
        bare: false,
        weight,
        enabled: true,
    }
}

pub fn plain(text: &str) -> Text {
    Text {
        kind: Some(Kind::Plain(text.to_owned())),
    }
}

/// A message without arguments. [`Told`] says what becomes of it.
pub fn message(id: &str) -> Text {
    Text {
        kind: Some(Kind::Message(PluginMessage {
            id: id.to_owned(),
            arguments: Vec::new(),
        })),
    }
}

/// The messages of a plugin by their names, and how often one was asked for.
#[derive(Default)]
pub struct Told {
    pub messages: BTreeMap<String, String>,
    pub asked: Mutex<Vec<String>>,
}

impl PageTexts for Told {
    fn tell(&self, text: &Text, to: &mut dyn core::fmt::Write) -> Option<Spent> {
        let Some(Kind::Message(message)) = &text.kind else {
            return None;
        };
        let asked = self.asked.lock();
        asked
            .unwrap_or_else(PoisonError::into_inner)
            .push(message.id.clone());
        let told = self.messages.get(&message.id)?;
        let is_cut = to.write_str(told).is_err();
        Some(Spent {
            source: told.len(),
            is_cut,
            ..Spent::default()
        })
    }
}

/// A board that shows `page` at [`PARTY_MS`], where presses go nowhere.
pub fn board_of(page: &Arc<Page>, touch: bool) -> PageBoard {
    let given = PageGiven {
        time: Arc::new(|| Some(PARTY_MS)),
        texts: Arc::new(Told::default()),
        touch,
        acts: Arc::new(|_: Action| true),
    };
    // Its time stands still, also that of its turns: all is drawn at once.
    let now = Instant::now();
    let board = PageBoard::among(given, &PageTurns::by(move || now));
    board.show(page);
    board
}

/// A board on which the button with this key has the next of these pages come. It and
/// what hears the button hold each other: it is there until the program ends.
pub fn stepping(
    key: &'static str,
    touch: bool,
    page: impl Fn(usize) -> Arc<Page> + Send + Sync + 'static,
) -> PageBoard {
    let shown: Arc<OnceLock<PageBoard>> = Arc::default();
    let (next, steps) = (Arc::clone(&shown), AtomicUsize::new(0));
    let first = page(0);
    let acts = move |action: Action| {
        let is_next = matches!(&action, Action::Pressed(pressed) if pressed == key);
        if let Some(board) = next.get().filter(|_| is_next) {
            board.show(&page(steps.fetch_add(1, Ordering::Relaxed) + 1));
        }
        true
    };
    let board = PageBoard::new(PageGiven {
        time: Arc::new(|| Some(PARTY_MS)),
        texts: Arc::new(Told::default()),
        touch,
        acts: Arc::new(acts),
    });
    board.show(&first);
    board.set_people(people());
    shown.get_or_init(|| board.clone());
    board
}

/// The people of the drawings.
pub fn people() -> Vec<PagePerson> {
    let names = ["Nora", "Mika", "Sara", "Ivan", "Leo", "Yuki"];
    let people = (1..).zip(names).map(|(user_id, name)| PagePerson {
        user_id,
        name: name.to_owned(),
        avatar: Avatar::monogram(name),
    });
    people.collect()
}

/// A square picture of `side` pixels, a PNG: a colour that runs into another.
///
/// # Panics
///
/// When it cannot be written, which memory always can.
pub fn cover(side: u32, from: [u8; 3], to: [u8; 3]) -> Bytes {
    let part = |x: u32, y: u32| f32::from(u16::try_from(x + y).unwrap_or(u16::MAX));
    let most = part(side, side);
    let picture = image::RgbImage::from_fn(side, side, |x, y| {
        let mixed = |at: usize| {
            let (from, to) = (f32::from(from[at]), f32::from(to[at]));
            (from + (to - from) * part(x, y) / most) as u8
        };
        image::Rgb([mixed(0), mixed(1), mixed(2)])
    });
    let mut file = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut file, image::ImageFormat::Png)
        .expect("a PNG in memory");
    file.into_inner().into()
}
