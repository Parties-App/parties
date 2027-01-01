//! Pages with many things of one kind, which are another page each time. What
//! such a page costs the window is measured for each kind
//! (`examples/plugin_page_load.rs`, `kinds`).

use std::sync::Arc;

use parties_plugin_api::{
    limits::{MAX_ASSET_FILES, MAX_FIELD_CHARS, MAX_PAGE_NODES},
    page::{
        Button, Color, Element, Fill, Length, Page, Picture, Progress, ProgressValue, Shadow,
        Shape, TextRole, Weight,
    },
};
use parties_proto::limits::MAX_PAGE_PICTURES;

use super::{PARTY_MS, Thing, button, cover, people, plain};
use crate::{
    components::plugin_page::PagePerson,
    model::{Avatar, Picture as Face},
};

/// What there is so much of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Row,
    Column,
    Stack,
    Scroll,
    Text,
    /// One of two pictures.
    Image,
    /// One of as many as there can be.
    Gallery,
    Icon,
    /// A member without a picture: somebody the party does not know.
    Letters,
    /// A member who has a picture: one of [`pictured_people`].
    Face,
    Button,
    Sign,
    /// A button with a picture on it.
    Card,
    Link,
    /// A link of 95 letters with a fill, a border and a shadow.
    LongLink,
    Bar,
    Clock,
    Divider,
    Field,
    /// A field with 95 letters in it, a symbol, and a button that empties it.
    LongField,
    /// A field with as many letters in it as one can have.
    FullField,
    Slider,
    Switch,
}

impl Kind {
    pub const ALL: [Self; 23] = [
        Self::Row,
        Self::Column,
        Self::Stack,
        Self::Scroll,
        Self::Text,
        Self::Image,
        Self::Gallery,
        Self::Icon,
        Self::Letters,
        Self::Face,
        Self::Button,
        Self::Sign,
        Self::Card,
        Self::Link,
        Self::LongLink,
        Self::Bar,
        Self::Clock,
        Self::Divider,
        Self::Field,
        Self::LongField,
        Self::FullField,
        Self::Slider,
        Self::Switch,
    ];

    /// As many of it as a page can have, by their number or by their texts: a prime
    /// number.
    const fn most(self) -> u32 {
        match self {
            Self::FullField => 251,
            _ => MOST,
        }
    }
}

/// In what each of them is another one each time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Other {
    /// Another text, picture, member or symbol.
    Content,
    Opacity,
    /// Fill, line, ink, corners and shadow.
    Look,
    Size,
    /// The same ones elsewhere in the list.
    Order,
    /// Nothing of the page before is on it.
    All,
}

impl Other {
    pub const ALL: [Self; 6] = [
        Self::Content,
        Self::Opacity,
        Self::Look,
        Self::Size,
        Self::Order,
        Self::All,
    ];
}

/// The pictures of a page of these.
pub fn names(kind: Kind) -> Vec<Picture> {
    let count = match kind {
        Kind::Image | Kind::Card => 2,
        Kind::Gallery => PICTURES,
        _ => 0,
    };
    (0..count).map(name).collect()
}

/// All of a package, and all an activity can have beside them.
const PICTURES: u32 = (MAX_ASSET_FILES + MAX_PAGE_PICTURES) as u32;

fn name(at: u32) -> Picture {
    if at < MAX_ASSET_FILES as u32 {
        Picture::Packed(format!("{at}.png"))
    } else {
        Picture::Given(format!("{at}"))
    }
}

/// The people of the drawings, each with a picture of their own.
pub fn pictured_people() -> Vec<PagePerson> {
    let people = (0_u8..).zip(people()).map(|(at, person)| {
        let picture = cover(64, [at * 40, 90, 200], [250, at * 30, 40]);
        let picture = Face::from_bytes(picture.to_vec());
        let avatar = Avatar::monogram(&person.name).with_picture(Some(picture));
        PagePerson { avatar, ..person }
    });
    people.collect()
}

/// So many people, each with another picture of `side` pixels.
pub fn crowd(count: u32, side: u32) -> Vec<PagePerson> {
    let people = (1..=count).map(|id| {
        let [_, high, middle, low] = id.to_be_bytes();
        let picture = cover(side, [high, middle, low], [250, 180, 90]);
        let avatar = Avatar::monogram("Nora");
        PagePerson {
            user_id: id.into(),
            name: format!("Nora {id}"),
            avatar: avatar.with_picture(Some(Face::from_bytes(picture.to_vec()))),
        }
    });
    people.collect()
}

/// The first `count` of a [`crowd`], each once in every one of these sizes. They
/// lie on each other: what is out of the page is not drawn, and so each is.
pub fn crowded(count: u32, sizes: &[f32]) -> Arc<Page> {
    let members = (1..=u64::from(count)).flat_map(|id| {
        let sizes = sizes.iter();
        sizes.map(move |size| Thing::avatar(format!("{id} {size}"), id, *size))
    });
    Thing::stack("crowd").holding(members).page()
}

/// The first `count` of a [`crowd`], each on a seat, which lie on each other. With
/// `by` they all sit so many seats further on.
pub fn seated(count: u32, size: f32, by: u32) -> Arc<Page> {
    let members = (0..count).map(|seat| {
        let member = 1 + (seat + count - by % count) % count;
        Thing::avatar(format!("seat {seat}"), member.into(), size)
    });
    Thing::stack("seats").holding(members).page()
}

/// As many things as a page can have in something that holds them.
pub const MOST: u32 = MAX_PAGE_NODES as u32 - 1;

/// `count` things of a kind in a list, which is a prime number, or as many as a
/// page can have of it. Two rounds after each other differ in `other`.
pub fn many(kind: Kind, other: Other, count: u32, round: u32) -> Arc<Page> {
    let count = count.min(kind.most());
    let content = if other == Other::Content { round } else { 0 };
    // Any step goes through all of a prime number.
    let step = match other {
        Other::Order => [1, count - 1, 7, 11, 13][round as usize % 5],
        _ => 1,
    };
    let things = (0..count).map(|at| {
        let at = at * step % count;
        let key = match other {
            Other::All => format!("thing {at} {round}"),
            _ => format!("thing {at}"),
        };
        styled(thing(kind, key, at + content, content), other, round)
    });
    let list = Thing::scroll("list").filling().reaching();
    list.holding(things).page()
}

fn thing(kind: Kind, key: String, at: u32, content: u32) -> Thing {
    let says = || format!("{} {at}", ["one", "two", "three"][content as usize % 3]);
    let picture = || name(at % 2);
    let member = || u64::from(at % 6) + 1;
    let sign = || ["close", "grip", "clock"][at as usize % 3];
    match kind {
        Kind::Row => Thing::row(key).high(10.0),
        Kind::Column => Thing::column(key).high(10.0),
        Kind::Stack => Thing::stack(key).high(10.0),
        Kind::Scroll => Thing::scroll(key).high(10.0),
        Kind::Text => Thing::line(key, TextRole::Body, &says()),
        Kind::Image => Thing::new(key, Element::Image(picture())).sized(20.0, 20.0),
        Kind::Gallery => Thing::new(key, Element::Image(name(at % PICTURES))).sized(20.0, 20.0),
        Kind::Icon => Thing::icon(key, sign()),
        Kind::Letters => Thing::avatar(key, 1_000 + u64::from(at), 20.0),
        Kind::Face => Thing::avatar(key, member(), 20.0),
        Kind::Button => Thing::button(key, Weight::Normal, &says()),
        Kind::Sign => Thing::sign(key, sign(), "Remove"),
        Kind::Card => {
            let card = Button {
                face: Some(picture()),
                ..button(Weight::Normal, "Card")
            };
            Thing::pressed(key, card).sized(30.0, 40.0)
        }
        Kind::Link => Thing::link(key, TextRole::Body, &says(), "https://example.org/"),
        Kind::LongLink => {
            let says = cycled(&says(), 95);
            let link = Thing::link(key, TextRole::Body, &says, "https://example.org/");
            styled(link, Other::Look, at)
        }
        Kind::Bar => {
            let bar = Progress {
                label: plain("How far it is"),
                shape: Shape::Bar,
                value: ProgressValue::Fixed((at % 10) as f32 / 10.0),
            };
            Thing::progress(key, bar).sized(100.0, 4.0)
        }
        Kind::Clock => Thing::clock(
            key,
            TextRole::Number,
            PARTY_MS + u64::from(at) * 1_000,
            false,
        ),
        Kind::Divider => Thing::new(key, Element::Divider).sized(100.0, 2.0),
        Kind::Field => Thing::field(key, "Search", &says()),
        Kind::FullField => {
            let all = MAX_FIELD_CHARS;
            let field = Thing::field(key, "Search", &cycled(&says(), all.into()));
            field.changed(|element| {
                if let Element::TextField(field) = element {
                    field.most = all;
                }
            })
        }
        Kind::LongField => Thing::field(key, "Search", &cycled(&says(), 95)).changed(|element| {
            if let Element::TextField(field) = element {
                (field.icon, field.clear) = (Some(sign().to_owned()), true);
            }
        }),
        Kind::Slider => Thing::slider(key, "How loud", (at % 11) as f32, [0.0, 10.0, 1.0]),
        Kind::Switch => Thing::toggle(key, &says(), at.is_multiple_of(2)),
    }
}

/// `words` again and again, until they have `count` letters.
fn cycled(words: &str, count: usize) -> String {
    format!("{words} ").chars().cycle().take(count).collect()
}

fn styled(thing: Thing, other: Other, round: u32) -> Thing {
    let part = (round % 5) as f32;
    let color = |red: u32| Color::Rgba([(red * 40 % 256) as u8, 120, 200, 255]);
    thing.styled(|style| match other {
        Other::Content | Other::Order | Other::All => {}
        Other::Opacity => style.opacity = 1.0 - part / 10.0,
        Other::Look => {
            style.fill = Some(Fill::Linear {
                degrees: 30.0 * part,
                from: color(round),
                to: color(round + 3),
            });
            style.border = Some(color(round + 1));
            style.ink = Some(color(round + 2));
            style.radius = part;
            style.shadow = Some(Shadow::Small);
        }
        Other::Size => {
            style.width = Length::Pixels(20.0 + part);
            style.height = Length::Pixels(20.0 + part);
        }
    })
}
