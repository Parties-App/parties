//! Pages at their bounds: as many nodes as there can be, as deep as they can
//! lie, with the lengths, the texts and the looks that cost most.

use std::sync::Arc;

use parties_plugin_api::{
    limits::{MAX_MEASURE, MAX_PAGE_DEPTH, MAX_PAGE_NODES, MAX_PAGE_TEXT_CHARS, MAX_PAGE_TEXT_LEN},
    page::{
        Align, Axis, Color, Element, Fill, Justify, Length, Page, Picture, Progress, ProgressValue,
        Scroll, Shadow, Shape, TextRole, ThemeColor, Timed, Weight,
    },
};

use parties_proto::limits::MAX_PAGE_PICTURES;

use super::{PARTY_MS, Thing, message, plain};

/// What holds others, one in the other, in each branch of a deep page: the
/// root is over them and a text at their end.
const BRANCH: usize = MAX_PAGE_DEPTH - 2;

/// What of a page costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hurt {
    /// Every length is as long as what is in it.
    Content,
    /// Every length is a share of what is there.
    Shares,
    /// Every length is a share of 0.
    Nothing,
    /// Some of each line want the whole across and others not, and the stacks
    /// are as large as what is in them.
    Mixed,
    /// Every side, gap and padding is as long as it can be.
    Huge,
    /// Everything is faded, has a shadow, a round edge and a run of colours.
    Looks,
}

impl Hurt {
    pub const ALL: [Self; 6] = [
        Self::Content,
        Self::Shares,
        Self::Nothing,
        Self::Mixed,
        Self::Huge,
        Self::Looks,
    ];
}

/// [`MAX_PAGE_NODES`] nodes, as deep as they can lie. `round` is in every text.
pub fn deep(hurt: Hurt, round: u32) -> Arc<Page> {
    let branches = (MAX_PAGE_NODES - 1) / (BRANCH + 1);
    let branches = (0..branches).map(|branch| {
        let end = Thing::line(
            format!("text {branch}"),
            TextRole::Title,
            &format!("{branch} {round}"),
        );
        (0..BRANCH).fold(end, |within, depth| {
            // Others beside it, so that there is something to share.
            hurting(holder(branch, depth), hurt, depth).holding([within])
        })
    });
    hurting(Thing::column("root"), hurt, 1)
        .holding(branches)
        .page()
}

fn holder(branch: usize, depth: usize) -> Thing {
    let key = format!("{branch} {depth}");
    match depth % 5 {
        0 => Thing::row(key),
        1 => Thing::column(key),
        2 => Thing::stack(key),
        3 => Thing::scroll(key),
        _ => Thing::new(
            key,
            Element::Scroll(Scroll {
                axis: Axis::Horizontal,
                movable: false,
            }),
        ),
    }
}

fn hurting(thing: Thing, hurt: Hurt, depth: usize) -> Thing {
    thing.styled(|style| match hurt {
        Hurt::Content => {}
        Hurt::Shares => (style.width, style.height) = (Length::Share(1.0), Length::Share(1.0)),
        Hurt::Nothing => (style.width, style.height) = (Length::Share(0.0), Length::Share(0.0)),
        Hurt::Mixed => {
            style.align = Align::Center;
            style.justify = Justify::Between;
            if depth.is_multiple_of(2) {
                style.width = Length::Share(1.0);
            } else if depth.is_multiple_of(3) {
                style.height = Length::Share(1.0);
            }
        }
        Hurt::Huge => {
            (style.width, style.height) =
                (Length::Pixels(MAX_MEASURE), Length::Pixels(MAX_MEASURE));
            style.gap = MAX_MEASURE;
        }
        Hurt::Looks => {
            style.opacity = 0.9;
            style.shadow = Some(Shadow::Large);
            style.radius = 40.0;
            style.fill = Some(Fill::Linear {
                degrees: 30.0,
                from: Color::Theme(ThemeColor::Accent),
                to: Color::Rgba([0, 0, 0, 40]),
            });
        }
    })
}

/// A list of [`MAX_PAGE_NODES`] nodes that all are seen or can be scrolled to,
/// where each round changes `changes` texts.
pub fn long_list(round: u32, changes: u32) -> Arc<Page> {
    const OF_A_ROW: u32 = 8;
    let rows = (MAX_PAGE_NODES as u32 - 1) / OF_A_ROW;
    // Another part of the list each time.
    let is_changed = |row: u32| (row + rows - round * changes % rows) % rows < changes;
    let rows = (0..rows).map(|row| {
        let count = if is_changed(row) { round } else { 0 };
        let titles = Thing::column(format!("titles {row}")).filling().holding([
            Thing::line(
                format!("title {row}"),
                TextRole::Strong,
                &format!("Track {row}"),
            ),
            Thing::line(
                format!("artist {row}"),
                TextRole::Detail,
                &format!("Played {count} times"),
            ),
        ]);
        Thing::row(format!("row {row}"))
            .filling()
            .gap(12.0)
            .styled(|style| style.align = Align::Center)
            .holding([
                Thing::icon(format!("grip {row}"), "grip"),
                titles,
                Thing::avatar(format!("face {row}"), u64::from(row % 6) + 1, 22.0),
                Thing::line(format!("time {row}"), TextRole::Number, "3:48"),
                Thing::sign(format!("cross {row}"), "close", "Remove"),
            ])
    });
    Thing::scroll("list")
        .filling()
        .reaching()
        .holding(rows)
        .page()
}

/// A flat list of so many texts, with one that is new at the top each time.
pub fn new_first(round: u32, count: u32) -> Arc<Page> {
    let keys = std::iter::once(count + round).chain(1..count);
    flat(keys.map(|key| Thing::line(format!("text {key}"), TextRole::Body, "x")))
}

/// A flat list of so many buttons, of which another one is first each time.
pub fn another_first(round: u32, count: u32) -> Arc<Page> {
    let first = round * 7 % count;
    let keys = std::iter::once(first).chain((0..count).filter(|key| *key != first));
    flat(keys.map(|key| Thing::sign(format!("sign {key}"), "close", "Remove")))
}

fn flat(things: impl IntoIterator<Item = Thing>) -> Arc<Page> {
    let list = Thing::scroll("list").filling().reaching();
    list.holding(things).page()
}

/// What of a page has another look each time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flicker {
    /// How much is seen of all of it.
    Opacity,
    /// Which of its buttons can be pressed.
    Off,
    /// The fill of its buttons.
    Fill,
    /// The colour of its texts.
    Ink,
}

impl Flicker {
    pub const ALL: [Self; 4] = [Self::Opacity, Self::Off, Self::Fill, Self::Ink];
}

/// A flat list of so many texts, or buttons of a symbol, that all have another
/// look each time and stay where they are.
pub fn flickering(what: Flicker, round: u32, count: u32) -> Arc<Page> {
    let color = Color::Rgba([(round * 40 % 256) as u8, 120, 200, 255]);
    let things = (0..count).map(|at| {
        let sign = || Thing::sign(format!("sign {at}"), "close", "Remove");
        let text = || Thing::line(format!("text {at}"), TextRole::Body, "x");
        match what {
            Flicker::Opacity => text(),
            Flicker::Ink => text().styled(|style| style.ink = Some(color)),
            Flicker::Fill => sign().styled(|style| style.fill = Some(Fill::Solid(color))),
            Flicker::Off => sign().changed(|element| {
                if let Element::Button(button) = element {
                    button.enabled = (at + round) % 5 > 1;
                }
            }),
        }
    });
    let list = Thing::scroll("list").filling().reaching().holding(things);
    let seen = match what {
        Flicker::Opacity => 1.0 - (round % 5) as f32 / 10.0,
        _ => 1.0,
    };
    list.styled(|style| style.opacity = seen).page()
}

/// So many long texts in a column that is a pixel wider or narrower each time:
/// one node differs, and all lines break elsewhere.
pub fn other_width(round: u32, count: usize) -> Arc<Page> {
    let words = "wide words wrap where a line ends and make the page long ";
    let long: String = words.chars().cycle().take(990).collect();
    let texts = (0..count).map(|at| {
        let text = plain(&format!("{at:03} {long}"));
        Thing::words(format!("text {at}"), TextRole::Title, 0, text)
    });
    let column = Thing::column("texts").wide(300.0 + (round % 150) as f32);
    let column = column.styled(|style| style.align = Align::Stretch);
    flat([column.holding(texts)])
}

/// Many short texts behind long ones that leave no more room than for them, and
/// before all one that is short and long in turns: one node differs, and the
/// short texts are there or not. Its messages are [`crowding_messages`].
pub fn crowded_out(round: u32) -> Arc<Page> {
    let line = |key: String, id: &str| Thing::words(key, TextRole::Body, 1, message(id));
    let first = if round.is_multiple_of(2) {
        "short"
    } else {
        "full"
    };
    let long = (0..65).map(|at| line(format!("long {at}"), "long"));
    let short = (0..1_900).map(|at| line(format!("short {at}"), "short"));
    let first = line("first".to_owned(), first);
    flat(std::iter::once(first).chain(long).chain(short))
}

pub fn crowding_messages() -> Vec<(String, String)> {
    // Four bytes a character.
    let faces = |count| "\u{1F600}".repeat(count);
    let messages = [
        ("long", faces(MAX_PAGE_TEXT_CHARS)),
        ("full", faces(536)),
        ("short", "x".to_owned()),
    ];
    messages.map(|(id, text)| (id.to_owned(), text)).into()
}

/// One member in as many places as there can be.
pub fn one_member_everywhere() -> Arc<Page> {
    let places = 0..MAX_PAGE_NODES - 1;
    flat(places.map(|at| Thing::avatar(format!("face {at}"), 1, 20.0)))
}

/// As much text as a page can have, in texts as long as one can be, which wrap.
/// For fifteen rounds no text is one that was there before: the toolkit keeps
/// what it laid out.
pub fn full_of_text(round: u32) -> Arc<Page> {
    const KEY: usize = "text 000".len();
    let words = "wide words wrap where a line ends and make the page long ";
    let long: String = words
        .chars()
        .cycle()
        .take(MAX_PAGE_TEXT_CHARS - 4)
        .collect();
    // Their keys count as well.
    let many = MAX_PAGE_TEXT_LEN / (MAX_PAGE_TEXT_CHARS + KEY);
    let texts = (0..many).map(|at| {
        let number = (at + round as usize * many) % 0x1000;
        let text = plain(&format!("{number:03x} {long}"));
        Thing::words(format!("text {at}"), TextRole::Title, 0, text)
    });
    Thing::scroll("texts")
        .filling()
        .reaching()
        .holding(texts)
        .page()
}

/// As many clocks and bars as there can be, which all run: the clocks change at
/// the same moments.
pub fn all_moving() -> Arc<Page> {
    let things = (0..MAX_PAGE_NODES as u64 - 1).map(|at| {
        if at.is_multiple_of(2) {
            return Thing::clock(format!("clock {at}"), TextRole::Number, PARTY_MS, true);
        }
        let timed = Timed {
            start_ms: PARTY_MS - 1_000,
            end_ms: PARTY_MS + 20_000,
            paused_at_ms: None,
        };
        let progress = Progress {
            label: plain("Time to act"),
            shape: Shape::Bar,
            value: ProgressValue::Left(timed),
        };
        Thing::progress(format!("bar {at}"), progress)
    });
    Thing::scroll("moving")
        .filling()
        .reaching()
        .holding(things)
        .page()
}

/// As many nodes as there can be, each of which shows the same picture, in
/// more sizes than it is made in.
pub fn one_picture_everywhere(name: &str) -> Arc<Page> {
    let shown = (1..MAX_PAGE_NODES).map(|at| {
        let side = 10.0 + (at % 50) as f32;
        Thing::image(format!("image {at}"), name).sized(side, side)
    });
    Thing::scroll("images")
        .filling()
        .reaching()
        .holding(shown)
        .page()
}

/// As many given pictures as a page can name, each on a button of its own.
pub fn full_of_pictures(side: f32) -> (Arc<Page>, Vec<Picture>) {
    let pictures = (0..MAX_PAGE_PICTURES).map(|at| Picture::Given(format!("picture {at}")));
    let pictures: Vec<_> = pictures.collect();
    let shown = pictures.iter().enumerate().map(|(at, picture)| {
        let mut button = super::button(Weight::Normal, "Card");
        button.face = Some(picture.clone());
        Thing::pressed(format!("card {at}"), button).sized(side, side)
    });
    let page = Thing::scroll("cards")
        .filling()
        .reaching()
        .holding(shown)
        .page();
    (page, pictures)
}
