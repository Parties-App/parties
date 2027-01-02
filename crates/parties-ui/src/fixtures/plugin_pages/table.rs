//! The table of poker as its spec draws it (`docs/design/specs/plugins.md`,
//! "Poker"), as far as a page without pictures of cards can: nobody plays here.
//! The same page follows itself with other things in other places, which is how a
//! plugin moves them.

use std::sync::Arc;

use parties_plugin_api::page::{
    Align, Color, Curve, Entrance, Fill, Justify, Motion, Page, Placement, Progress, ProgressValue,
    Shadow, Shape, TextRole, Timed, Weight,
};

use super::{
    PARTY_MS, PageBoard, Thing, plain,
    poker::{
        IVORY, IVORY_QUIET, PLATE, PLATE_LINE, ROOM, ROOM_LIT, TURN, all, bar, colored, session,
    },
    stepping,
};

const IVORY_INK: [u8; 4] = [0x1E, 0x23, 0x28, 0xFF];
const RED_INK: [u8; 4] = [0xB3, 0x26, 0x1E, 0xFF];
const CLOTH: [u8; 4] = [0x1F, 0x5A, 0x47, 0xFF];
const CLOTH_LIT: [u8; 4] = [0x2F, 0x7A, 0x60, 0xFF];
const RIM: [u8; 4] = [0x5A, 0x3B, 0x22, 0xFF];
const BACK: [u8; 4] = [0x7A, 0x2A, 0x33, 0xFF];
const SLOT: [u8; 4] = [0, 0, 0, 0x2E];
const SLOT_LINE: [u8; 4] = [0xFF, 0xFF, 0xFF, 0x33];

/// From this width on the table lies beside "This session", and below it upright.
const BESIDE: f32 = 1_040.0;
const WIDE: f32 = 640.0;
/// From this width on all one can do stands in one line.
const BAR: f32 = 860.0;

/// A table and the places on it, each of its middle.
struct Places {
    size: (f32, f32),
    cloth: [f32; 4],
    seats: [(f32, f32); 6],
    face: f32,
    plate: (f32, f32),
    cards: [(f32, f32); 5],
    card: (f32, f32),
    pot: (f32, f32),
    own: (f32, f32),
}

const LYING: Places = Places {
    size: (848.0, 576.0),
    cloth: [422.0, 286.0, 704.0, 440.0],
    seats: [
        (270.0, 492.0),
        (80.0, 278.0),
        (226.0, 92.0),
        (422.0, 92.0),
        (618.0, 92.0),
        (764.0, 278.0),
    ],
    face: 64.0,
    plate: (116.0, 44.0),
    cards: [
        (246.0, 268.0),
        (334.0, 268.0),
        (422.0, 268.0),
        (510.0, 268.0),
        (598.0, 268.0),
    ],
    card: (78.0, 109.0),
    pot: (422.0, 364.0),
    own: (422.0, 466.0),
};

const UPRIGHT: Places = Places {
    size: (390.0, 464.0),
    cloth: [195.0, 226.0, 330.0, 360.0],
    seats: [
        (88.0, 410.0),
        (48.0, 226.0),
        (70.0, 62.0),
        (195.0, 48.0),
        (320.0, 62.0),
        (342.0, 226.0),
    ],
    face: 48.0,
    plate: (88.0, 38.0),
    cards: [
        (91.0, 200.0),
        (143.0, 200.0),
        (195.0, 200.0),
        (247.0, 200.0),
        (299.0, 200.0),
    ],
    card: (47.0, 66.0),
    pot: (195.0, 268.0),
    own: (228.0, 396.0),
};

/// The own seat is the first, and then they go round as they act.
const SEATS: [(u64, &str, &str); 6] = [
    (1, "You", "2,005"),
    (2, "Mika", "3,160"),
    (3, "Sara", "1,880"),
    (4, "Ivan", "640"),
    (5, "Leo", "2,000"),
    (6, "Yuki", "2,320"),
];
/// Who threw their cards away.
const FOLDED: u64 = 5;
/// Whose turn it is.
const NEXT: usize = 0;
const CARDS: [(&str, &str, bool); 5] = [
    ("10", "\u{2660}", false),
    ("J", "\u{2665}", true),
    ("Q", "\u{2660}", false),
    ("4", "\u{2666}", true),
    ("K", "\u{2660}", false),
];
const OWN: [(&str, &str, bool); 2] = [("A", "\u{2660}", false), ("9", "\u{2663}", false)];

/// How far a hand is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// The cards are gathered.
    Before,
    /// Everybody has two, and bets lie before them.
    Dealt,
    /// The bets are in the pot, and five cards lie on the table.
    Table,
    /// What counts rises and the rest goes back.
    Shown,
}

impl Moment {
    pub const ALL: [Self; 4] = [Self::Before, Self::Dealt, Self::Table, Self::Shown];
}

/// The page of the table for a place of this size.
pub fn poker_table((width, high): (f32, f32), moment: Moment) -> Arc<Page> {
    let places = if width > high && width >= WIDE {
        &LYING
    } else {
        &UPRIGHT
    };
    let (wide, tall) = places.size;
    let scene = Thing::scene("table", wide, tall).filling().reaching();
    let table = Thing::column("game").filling().reaching().gap(12.0);
    let table = table.holding([scene.holding(things(places, moment)), turn_bar(width)]);
    let lit = Fill::Radial {
        from: Color::Rgba(ROOM_LIT),
        to: Color::Rgba(ROOM),
    };
    let beside = (width >= BESIDE).then(session);
    Thing::row("poker")
        .filling()
        .reaching()
        .gap(12.0)
        .holding([table].into_iter().chain(beside))
        .styled(|style| {
            style.fill = Some(lit);
            style.padding = all(12.0);
        })
        .page()
}

/// A board with the table on it, where "Call 116" has the hand go on.
pub fn dealing(size: (f32, f32), touch: bool) -> PageBoard {
    stepping("call", touch, move |step| {
        poker_table(size, Moment::ALL[step % Moment::ALL.len()])
    })
}

fn things(places: &Places, moment: Moment) -> Vec<Thing> {
    let [x, y, width, height] = places.cloth;
    let cloth = Thing::stack("cloth").sized(width, height).at(x, y);
    let cloth = cloth.styled(|style| {
        style.fill = Some(Fill::Radial {
            from: Color::Rgba(CLOTH_LIT),
            to: Color::Rgba(CLOTH),
        });
        style.border = Some(Color::Rgba(RIM));
        style.radius = height / 2.0;
        style.shadow = Some(Shadow::Large);
    });
    let slots = (0..).zip(places.cards).map(|(at, (x, y))| {
        let (width, height) = places.card;
        let slot = Thing::stack(format!("slot {at}"))
            .sized(width, height)
            .at(x, y);
        slot.styled(|style| {
            style.fill = Some(Fill::Solid(Color::Rgba(SLOT)));
            style.border = Some(Color::Rgba(SLOT_LINE));
            style.radius = 8.0;
        })
    });
    let seats = (0..SEATS.len()).map(|at| seat(places, at));
    let mut things: Vec<_> = [cloth].into_iter().chain(slots).chain(seats).collect();
    things.push(pot(places, moment));
    if moment != Moment::Before {
        things.extend(dealt(places));
        things.extend(bets(places, moment));
    }
    if matches!(moment, Moment::Table | Moment::Shown) {
        things.extend(on_table(places, moment));
    }
    things
}

/// The picture, what is written under it, and on whoever is next how long they have.
fn seat(places: &Places, at: usize) -> Thing {
    let (member, name, chips) = SEATS[at];
    let key = |what: &str| format!("{what} {member}");
    let is_out = member == FOLDED;
    let face = Thing::avatar(key("face"), member, places.face);
    let face = face.styled(|style| style.opacity = if is_out { 0.28 } else { 1.0 });
    let mut around = Thing::stack(key("around"))
        .sized(places.face * 78.0 / 64.0, places.face * 78.0 / 64.0)
        .styled(|style| (style.align, style.justify) = (Align::Center, Justify::Center))
        .holding([face]);
    if at == NEXT {
        around = around.holding([colored(time_left(), TURN)]);
    }
    if is_out {
        let word = Thing::line(key("folded"), TextRole::Caption, "Folded");
        around = around.holding([colored(word, IVORY)]);
    }
    let (width, height) = places.plate;
    let plate = Thing::column(key("plate")).sized(width, height).holding([
        colored(Thing::line(key("name"), TextRole::Label, name), IVORY),
        colored(
            Thing::line(key("chips"), TextRole::Detail, chips),
            IVORY_QUIET,
        ),
    ]);
    let plate = plate.styled(|style| {
        style.fill = Some(Fill::Solid(Color::Rgba(PLATE)));
        style.border = Some(Color::Rgba(PLATE_LINE));
        style.radius = 10.0;
        (style.align, style.justify) = (Align::Center, Justify::Center);
    });
    let (x, y) = places.seats[at];
    let seat = Thing::column(key("seat")).at(x, y).holding([around, plate]);
    seat.named(&format!("{name}, {chips} chips"))
        .styled(|style| style.align = Align::Center)
}

fn time_left() -> Thing {
    let end_ms = PARTY_MS + 18_400;
    let left = Progress {
        label: plain("The time you have"),
        shape: Shape::Ring,
        value: ProgressValue::Left(Timed {
            start_ms: end_ms - 30_000,
            end_ms,
            paused_at_ms: None,
        }),
    };
    Thing::progress("time left", left)
}

const fn motion(ms: u16, delay_ms: u16, curve: Curve) -> Motion {
    Motion {
        ms,
        delay_ms,
        curve,
    }
}

/// It comes from there, as it is there.
fn comes(thing: Thing, (x, y): (f32, f32), degrees: f32) -> Thing {
    let place = Placement {
        x,
        y,
        degrees,
        scale: 1.0,
        above: 0,
    };
    let entrance = Entrance {
        place: Some(place),
        opacity: 0.0,
    };
    thing.styled(|style| style.entrance = Some(entrance))
}

/// Two cards for everybody who plays, one after the other and round the table, from
/// the middle of its upper side.
fn dealt(places: &Places) -> Vec<Thing> {
    let (width, height) = places.card;
    let middle = places.size.0 / 2.0;
    let mut cards = Vec::new();
    for round in 0..2_u16 {
        let seats = SEATS.iter().enumerate();
        for (at, (member, ..)) in seats.filter(|(_, seat)| seat.0 != FOLDED) {
            let order = cards.len() as u16;
            let key = format!("card {round} of {member}");
            let side = f32::from(round) * 2.0 - 1.0;
            let card = if at == NEXT {
                let (x, y) = places.own;
                card(&key, OWN[usize::from(round)], (width, height))
                    .at(x + side * width * 0.42, y)
                    .placed(|place| (place.degrees, place.scale) = (side * 5.0, 1.2))
            } else {
                let (x, y) = places.seats[at];
                let x = x + (places.face * 0.5 + 18.0) * (middle - x).signum() + side * 7.0;
                let size = (width * 0.5, height * 0.5);
                back(&key, size)
                    .at(x, y - places.plate.1 * 0.5)
                    .placed(|place| place.degrees = side * 8.0)
            };
            let card = card.goes(motion(220, order * 70, Curve::Settle));
            cards.push(comes(card, (middle, 0.0), -60.0));
        }
    }
    cards
}

/// What everybody put in, which goes into the pot when it is counted.
fn bets(places: &Places, moment: Moment) -> Vec<Thing> {
    let lies = |at: usize| {
        let (x, y) = places.seats[at];
        let (to_x, to_y) = (places.pot.0 - x, places.cards[0].1 - y);
        let part = 92.0 / to_x.hypot(to_y).max(92.0);
        (x + to_x * part, y + to_y * part)
    };
    let seats = (1..SEATS.len()).filter(|at| SEATS[*at].0 != FOLDED);
    let bets = seats.map(|at| {
        let from = places.seats[at];
        let is_in = moment != Moment::Dealt;
        let (x, y) = if is_in { places.pot } else { lies(at) };
        let bet = chip(&format!("bet {at}")).at(x, y);
        let bet = bet.styled(|style| style.opacity = if is_in { 0.0 } else { 1.0 });
        let ms = if is_in { 260 } else { 200 };
        comes(bet.goes(motion(ms, 0, Curve::Smooth)), from, 0.0)
    });
    bets.collect()
}

fn chip(key: &str) -> Thing {
    Thing::stack(key).sized(24.0, 24.0).styled(|style| {
        style.fill = Some(Fill::Solid(Color::Rgba(TURN)));
        style.border = Some(Color::Rgba(IVORY));
        style.radius = 12.0;
        style.shadow = Some(Shadow::Small);
    })
}

fn pot(places: &Places, moment: Moment) -> Thing {
    let pot = if moment == Moment::Before {
        "30"
    } else {
        "480"
    };
    let (x, y) = places.pot;
    Thing::row("pot").at(x, y).gap(8.0).holding([
        colored(Thing::line("pot word", TextRole::Label, "Pot"), IVORY_QUIET),
        colored(Thing::line("pot chips", TextRole::Strong, pot), IVORY),
    ])
}

/// Three cards, and then one and one. Of the five three count.
fn on_table(places: &Places, moment: Moment) -> Vec<Thing> {
    let deck = places.cards[2];
    let cards = (0..)
        .zip(CARDS)
        .zip(places.cards)
        .map(|((at, face), (x, y))| {
            let key = format!("table card {at}");
            let counts = at != 3;
            let (lift, opacity) = match (moment, counts) {
                (Moment::Shown, true) => (-8.0, 1.0),
                (Moment::Shown, false) => (6.0, 0.35),
                _ => (0.0, 1.0),
            };
            let card = card(&key, face, places.card).at(x, y + lift);
            let card = card.styled(|style| {
                style.opacity = opacity;
                if moment == Moment::Shown && counts {
                    style.border = Some(Color::Rgba(TURN));
                }
            });
            let goes = if moment == Moment::Shown {
                motion(260, at * 60, Curve::Smooth)
            } else {
                motion(260, at * 90, Curve::Settle)
            };
            comes(card.goes(goes), (deck.0, deck.1 - 90.0), 0.0)
        });
    cards.collect()
}

fn paper(key: &str, (width, height): (f32, f32), fill: [u8; 4]) -> Thing {
    Thing::column(key).sized(width, height).styled(|style| {
        style.fill = Some(Fill::Solid(Color::Rgba(fill)));
        style.border = Some(Color::Rgba([0, 0, 0, 0x40]));
        style.radius = width * 0.1;
        style.shadow = Some(Shadow::Small);
        (style.align, style.justify) = (Align::Center, Justify::Center);
    })
}

fn card(key: &str, (rank, suit, is_red): (&str, &str, bool), size: (f32, f32)) -> Thing {
    let ink = if is_red { RED_INK } else { IVORY_INK };
    let words = |what: &str, text: &str| {
        let role = if size.0 > 60.0 {
            TextRole::Title
        } else {
            TextRole::Strong
        };
        colored(Thing::line(format!("{what} of {key}"), role, text), ink)
    };
    paper(key, size, IVORY)
        .named(&format!("{rank}{suit}"))
        .holding([words("rank", rank), words("suit", suit)])
}

fn back(key: &str, size: (f32, f32)) -> Thing {
    paper(key, size, BACK)
}

fn turn_bar(width: f32) -> Thing {
    if width >= BAR {
        return bar();
    }
    Thing::row("bar").filling().gap(8.0).holding([
        Thing::button("fold", Weight::Danger, "Fold")
            .filling()
            .high(48.0),
        Thing::button("call", Weight::Primary, "Call 116")
            .filling()
            .high(48.0),
    ])
}
