//! What a person of a table of poker has beside it
//! (`docs/design/specs/plugins.md`, "Poker"): whose turn it is, and the panel
//! "This session". The table itself is in [`super::table`].

use std::sync::Arc;

use parties_plugin_api::page::{
    Align, Axis, Color, Element, Fill, Justify, Page, Progress, ProgressValue, Scroll, Shape,
    Sides, TextRole, Timed, Weight,
};

use super::{PARTY_MS, PageBoard, Thing, people, plain};

pub(super) const ROOM: [u8; 4] = [0x14, 0x1A, 0x18, 0xFF];
pub(super) const ROOM_LIT: [u8; 4] = [0x2B, 0x3A, 0x34, 0xFF];
pub(super) const IVORY: [u8; 4] = [0xF6, 0xF1, 0xE6, 0xFF];
pub(super) const IVORY_QUIET: [u8; 4] = [0xD9, 0xD2, 0xC3, 0xFF];
pub(super) const PLATE: [u8; 4] = [0x0E, 0x14, 0x11, 0xD9];
pub(super) const PLATE_LINE: [u8; 4] = [0xFF, 0xFF, 0xFF, 0x21];
pub(super) const TURN: [u8; 4] = [0xFF, 0xC5, 0x34, 0xFF];
const WON: [u8; 4] = [0x8F, 0xE3, 0xB6, 0xFF];
const LOST: [u8; 4] = [0xFF, 0xA9, 0xA0, 0xFF];

/// From this width on the page has more room around everything.
const WIDE: f32 = 640.0;
/// From this width on all one can do in their turn stands in one line.
const IN_ONE: f32 = 860.0;
/// From this width on the three amounts have room over the slider.
const AMOUNTS: f32 = 380.0;
/// From this width on the panel "This session" stands beside the seats.
const BESIDE: f32 = 1_040.0;

const SEATS: [(u64, &str, &str, &str); 5] = [
    (2, "Mika", "3,160", "+1,160"),
    (3, "Sara", "1,880", "\u{2212}120"),
    (4, "Ivan", "640", "\u{2212}1,360"),
    (5, "Leo", "2,000", "0"),
    (6, "Yuki", "2,320", "+320"),
];

/// The page for a place of this width, and a board with everything it shows.
pub fn poker_session(width: f32, touch: bool) -> (Arc<Page>, PageBoard) {
    let page = root(width).page();
    let board = super::board_of(&page, touch);
    board.set_people(people());
    board.set_speaking([3].into());
    (page, board)
}

fn root(width: f32) -> Thing {
    let is_wide = width >= WIDE;
    let table = Thing::column("table").filling().reaching().gap(14.0);
    let table = table.holding([
        seats(),
        Thing::column("rest").reaching(),
        turn(),
        if width >= IN_ONE {
            bar()
        } else {
            raising(width)
        },
    ]);
    let (root, inside) = if width >= BESIDE {
        (Thing::row("poker"), vec![table, session()])
    } else {
        (Thing::column("poker"), vec![table])
    };
    let lit = Fill::Radial {
        from: Color::Rgba(ROOM_LIT),
        to: Color::Rgba(ROOM),
    };
    root.filling()
        .reaching()
        .gap(16.0)
        .holding(inside)
        .styled(|style| {
            style.fill = Some(lit);
            style.padding = all(if is_wide { 20.0 } else { 12.0 });
        })
}

pub(super) fn all(side: f32) -> Sides {
    Sides {
        top: side,
        right: side,
        bottom: side,
        left: side,
    }
}

pub(super) fn colored(thing: Thing, color: [u8; 4]) -> Thing {
    thing.styled(|style| style.ink = Some(Color::Rgba(color)))
}

fn plate(thing: Thing) -> Thing {
    thing.styled(|style| {
        style.fill = Some(Fill::Solid(Color::Rgba(PLATE)));
        style.border = Some(Color::Rgba(PLATE_LINE));
        style.radius = 14.0;
        style.padding = all(12.0);
    })
}

/// The others, in a row that scrolls where there is no room for all.
fn seats() -> Thing {
    let seats = SEATS.map(|(member, name, chips, _)| {
        let key = |what: &str| format!("{what} {member}");
        let is_out = member == 5;
        let seat = plate(Thing::column(key("seat"))).wide(88.0).gap(6.0);
        let face = Thing::avatar(key("face"), member, 40.0);
        let (face, plays) = if is_out {
            (folded(&key("folded"), face), ", folded")
        } else {
            (face, "")
        };
        let said = format!("{name}, {chips} chips{plays}");
        let seat = seat.named(&said).holding([
            face,
            colored(Thing::line(key("name"), TextRole::Label, name), IVORY),
            colored(
                Thing::line(key("chips"), TextRole::Caption, chips),
                IVORY_QUIET,
            ),
        ]);
        seat.styled(|style| style.align = Align::Center)
    });
    let scroll = Scroll {
        axis: Axis::Horizontal,
        movable: false,
    };
    let seats = Thing::new("seats", Element::Scroll(scroll))
        .filling()
        .gap(10.0)
        .holding(seats);
    seats.styled(|style| {
        style.padding = all(2.0);
        // For the bar of the scroll, which lies over what it holds.
        style.padding.bottom = 8.0;
    })
}

/// Only the picture is dimmed: who it is and what they have stays to be read.
fn folded(key: &str, face: Thing) -> Thing {
    let word = colored(Thing::line(key, TextRole::Caption, "Folded"), IVORY);
    let place = Thing::stack(format!("{key} place")).filling().high(40.0);
    place
        .styled(|style| (style.align, style.justify) = (Align::Center, Justify::Center))
        .holding([face.styled(|style| style.opacity = 0.28), word])
}

/// Whose turn it is, how long they have, and that as a bar.
fn turn() -> Thing {
    let end_ms = PARTY_MS + 18_400;
    let left = Progress {
        label: plain("The time you have"),
        shape: Shape::Bar,
        value: ProgressValue::Left(Timed {
            start_ms: end_ms - 30_000,
            end_ms,
            paused_at_ms: None,
        }),
    };
    let words = Thing::row("turn words").filling().gap(8.0).holding([
        colored(Thing::line("turn", TextRole::Strong, "Your turn"), TURN),
        colored(
            Thing::clock("turn left", TextRole::Number, end_ms, false),
            IVORY,
        ),
        colored(
            Thing::line("pot", TextRole::Detail, "480 in the pot"),
            IVORY_QUIET,
        ),
    ]);
    let bar = colored(Thing::progress("turn bar", left), TURN)
        .filling()
        .high(4.0);
    Thing::column("turn block")
        .filling()
        .gap(8.0)
        .holding([words, bar])
}

/// What one can do in their turn: fold, call, or raise to what the slider says.
pub(super) fn bar() -> Thing {
    let line = colored(Thing::new("bar line", Element::Divider), PLATE_LINE).high(52.0);
    let row = plate(Thing::row("bar")).filling().gap(10.0);
    row.styled(|style| style.align = Align::Center).holding([
        Thing::button("fold", Weight::Danger, "Fold").wide(92.0),
        Thing::button("call", Weight::Primary, "Call 116").wide(116.0),
        line,
        Thing::column("raise to")
            .filling()
            .gap(8.0)
            .holding([amounts(), raise_to()]),
        raise().wide(128.0),
    ])
}

/// The bar where there is no room for all of it, once one pressed "Raise". At the
/// least size of a page the three amounts go.
fn raising(width: f32) -> Thing {
    let keys = Thing::row("raising keys").filling().gap(8.0).holding([
        Thing::sign("raise no more", "close", "Do not raise").sized(48.0, 48.0),
        raise().filling().high(48.0),
    ]);
    let column = plate(Thing::column("bar")).filling().gap(12.0);
    let amounts = (width >= AMOUNTS).then(|| {
        let [least, half, all_in] = three(44.0).map(Thing::filling);
        let row = Thing::row("amounts").filling().gap(8.0);
        row.holding([least, half, all_in])
    });
    column.holding([raise_to()].into_iter().chain(amounts).chain([keys]))
}

/// The buttons that set the slider.
fn three(high: f32) -> [Thing; 3] {
    [
        ("least", "Least"),
        ("half", "Half the pot"),
        ("all in", "All in"),
    ]
    .map(|(key, label)| Thing::button(key, Weight::Normal, label).high(high))
}

fn amounts() -> Thing {
    let [least, half, all_in] = three(28.0);
    let words = Thing::line("raise words", TextRole::Label, "Raise to");
    let row = Thing::row("amounts").filling().gap(6.0).holding([
        colored(words, IVORY).filling(),
        least,
        half,
        all_in,
    ]);
    row.styled(|style| style.align = Align::Center)
}

/// In steps of the small blind, and never less than one may raise.
fn raise_to() -> Thing {
    Thing::slider("raise to what", "Raise to", 960.0, [240.0, 2_005.0, 10.0]).filling()
}

fn raise() -> Thing {
    Thing::button("raise", Weight::Normal, "Raise to 960")
}

pub(super) fn session() -> Thing {
    let rows = SEATS.map(|(member, name, _, won)| {
        let key = |what: &str| format!("{what} of {member}");
        let color = match won.chars().next() {
            Some('+') => WON,
            Some('\u{2212}') => LOST,
            _ => IVORY_QUIET,
        };
        let row = Thing::row(key("row")).filling().high(24.0).gap(8.0);
        row.styled(|style| style.align = Align::Center).holding([
            Thing::avatar(key("face"), member, 20.0).named(""),
            colored(Thing::line(key("name"), TextRole::Detail, name), IVORY).filling(),
            colored(Thing::line(key("won"), TextRole::Number, won), color),
        ])
    });
    let title = colored(
        Thing::line("session title", TextRole::Heading, "This session"),
        IVORY,
    );
    let since = Thing::line("since", TextRole::Caption, "Since 20:14, 42 hands");
    let line = Thing::new("session line", Element::Divider);
    plate(Thing::column("session"))
        .wide(224.0)
        .reaching()
        .gap(8.0)
        .holding(
            [
                title,
                colored(since, IVORY_QUIET),
                colored(line, PLATE_LINE),
            ]
            .into_iter()
            .chain(rows),
        )
}
