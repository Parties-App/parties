//! The cards: those on the table, those of the others, one's own.
//!
//! A card goes by the seat or the place it is for and never by what it is, so
//! no key, name or text says more than its picture. What others have is not
//! known here before they show it.

use parties_plugin::client::build::{Curve, Shadow, image, motion, packed, place, stack};
use poker_rules::{Card, Ending, Seat};

use super::look::{Thing, above, slot, slot_line, turn, veil};
use super::motion::{BOARD_MS, DEAL_EACH_MS, DEAL_MS, End, LIFT_EACH_MS, LIFT_MS};
use super::names::{card_name, card_picture};
use super::place::Point;
use super::table::Around;

/// How far a card that counts rises at the showdown, and another one falls. A
/// small one goes less far, or it would lie over the name of its seat.
const RISES: f32 = 8.0;
const FALLS: f32 = 6.0;
/// The least height of a card that goes all of that way.
const GOES_ALL: f32 = 62.0;
/// The corner of a card on a card of this width.
const CORNER: f32 = 11.0 / 120.0;

/// One card where it lies.
struct Lying {
    key: String,
    /// None for the back of one.
    face: Option<Card>,
    at: Point,
    degrees: f32,
    size: Point,
    above: i16,
    /// It comes from the deck just now: after this long, and in so long.
    comes: Option<(u16, u16)>,
    is_pale: bool,
}

/// All cards, but for the places where none lies yet.
pub fn all(around: &Around<'_>) -> Vec<Thing> {
    let counting = counting(around);
    let hands = around.seats.iter().flat_map(|seat| of_seat(around, *seat));
    let cards = board(around).chain(hands);
    cards
        .map(|card| drawn(around, card, counting.as_deref()))
        .collect()
}

/// The places on the table where no card lies yet, or one just comes.
pub fn slots(around: &Around<'_>) -> Vec<Thing> {
    let spots = around.spots;
    let look = around.moment.look;
    let first = look.board.saturating_sub(look.fresh);
    let free = (0..).zip(spots.board).skip(first);
    let slots = free.map(|(at, (x, y))| {
        stack()
            .key(format!("slot {at}"))
            .name("")
            .width(spots.card.0)
            .height(spots.card.1)
            .radius(spots.card.0 * CORNER)
            .fill(slot())
            .border(slot_line())
            .place(place(x, y).above(above::SEAT))
            .into()
    });
    slots.collect()
}

/// The cards that make the hand that won the main pot, in the order in which
/// they rise. Of several that share it all of theirs do. None before the
/// showdown is told.
fn counting(around: &Around<'_>) -> Option<Vec<Card>> {
    let Some(Ending::Showdown { won, .. }) = around.moment.ending() else {
        return None;
    };
    let shares = won.first().into_iter().flat_map(|won| &won.shares);
    let of_best = shares
        .filter_map(|share| share.best)
        .flat_map(|best| best.cards);
    let of_best: Vec<_> = of_best.collect();
    let board = around.moment.table().map_or(&[][..], |table| &table.board);
    let on_table = board.iter().copied().filter(|card| of_best.contains(card));
    let in_hands = of_best.iter().copied().filter(|card| !board.contains(card));
    Some(on_table.chain(in_hands).collect())
}

fn board<'a>(around: &'a Around<'_>) -> impl Iterator<Item = Lying> + 'a {
    let look = around.moment.look;
    let cards = around.moment.table().map_or(&[][..], |table| &table.board);
    let spots = (0_u16..).zip(around.spots.board);
    let lying = cards.iter().take(look.board).zip(spots);
    let old = look.board.saturating_sub(look.fresh);
    let old = u16::try_from(old).unwrap_or(0);
    lying.map(move |(card, (place, at))| Lying {
        key: format!("board {} {place}", look.hand),
        face: Some(*card),
        at,
        degrees: 0.0,
        size: around.spots.card,
        above: above::CARD,
        comes: place
            .checked_sub(old)
            .map(|nth| (nth * DEAL_EACH_MS, BOARD_MS)),
        is_pale: false,
    })
}

/// The two cards of whoever plays the hand at this seat.
fn of_seat(around: &Around<'_>, seat: Seat) -> Vec<Lying> {
    let moment = &around.moment;
    let (Some(sitting), Some(table)) = (moment.sitting(seat), moment.table()) else {
        return Vec::new();
    };
    let Some(view) = moment.playing(sitting) else {
        return Vec::new();
    };
    let spots = around.spots;
    let own = table.own.filter(|_| sitting.member == moment.me);
    if let Some(own) = own {
        let [first, second] = spots.own_cards;
        return around.two(seat, |nth| Hand {
            face: Some(own.cards[nth]),
            at: [first, second][nth],
            degrees: [-6.0, 6.0][nth],
            size: spots.own_card,
            is_pale: view.folded,
        });
    }
    let Some(at) = around.spot(seat) else {
        return Vec::new();
    };
    if view.folded {
        return Vec::new();
    }
    let side = |nth: usize, gap: f32| [-gap / 2.0, gap / 2.0][nth];
    let shown = match moment.ending() {
        Some(Ending::BrokenOff) => return Vec::new(),
        Some(Ending::Showdown { shown, .. }) => shown.iter().find(|shown| shown.seat == seat),
        _ => None,
    };
    let size = &spots.seat;
    around.two(seat, |nth| match shown {
        Some(shown) => Hand {
            face: Some(shown.cards[nth]),
            at: (at.shown.0 + side(nth, size.face_gap), at.shown.1),
            degrees: 0.0,
            size: size.face,
            is_pale: false,
        },
        None => Hand {
            face: None,
            at: (at.cards.0 + side(nth, size.back_gap), at.cards.1),
            degrees: [-9.0, 8.0][nth],
            size: size.back,
            is_pale: false,
        },
    })
}

/// One of the two cards of a seat.
struct Hand {
    face: Option<Card>,
    at: Point,
    degrees: f32,
    size: Point,
    is_pale: bool,
}

impl Around<'_> {
    fn two(&self, seat: Seat, of: impl Fn(usize) -> Hand) -> Vec<Lying> {
        let look = self.moment.look;
        let dealt = (0_u16..).zip(&look.dealt);
        let mut dealt = dealt.filter(|(_, to)| **to == seat).map(|(nth, _)| nth);
        let both = (0..2).map(|nth| {
            let Hand {
                face,
                at,
                degrees,
                size,
                is_pale,
            } = of(nth);
            Lying {
                key: format!("card {} {} {nth}", look.hand, seat.number()),
                face,
                at,
                degrees,
                size,
                above: above::CARD + i16::from(nth == 1),
                comes: dealt
                    .next()
                    .map(|nth| (nth.saturating_mul(DEAL_EACH_MS), DEAL_MS)),
                is_pale,
            }
        });
        both.collect()
    }
}

fn drawn(around: &Around<'_>, card: Lying, counting: Option<&[Card]>) -> Thing {
    let picture = card
        .face
        .map_or_else(|| "back.png".to_owned(), card_picture);
    let (width, height) = card.size;
    let radius = card.size.0 * CORNER;
    let picture = image(packed(picture))
        .width(width)
        .height(height)
        .radius(radius);
    let mut node = stack()
        .key(card.key)
        .width(width)
        .height(height)
        .radius(radius)
        .shadow(Shadow::Small)
        .with(picture);
    // In the shape of the card, over its picture. Nothing shines through one that
    // does not count: two of them lie over each other.
    let over = || stack().width(width).height(height).radius(radius);
    if let Some(face) = card.face {
        node = node.name(card_name(face));
    }
    let (x, mut y) = card.at;
    let mut is_pale = card.is_pale;
    if let (Some(counting), Some(face)) = (counting, card.face) {
        let nth = counting.iter().position(|one| *one == face);
        let share = (card.size.1 / GOES_ALL).min(1.0);
        // What is down already stays there.
        if nth.is_some() && !is_pale {
            y -= RISES * share;
            node = node.with(over().border(turn()));
        } else {
            y += FALLS * share;
            is_pale = true;
        }
        if around.moment.look.end == End::Shown {
            let nth = nth.and_then(|nth| u16::try_from(nth).ok()).unwrap_or(0);
            node = node.motion(motion(LIFT_MS).after(nth.saturating_mul(LIFT_EACH_MS)));
        }
    }
    if let Some((after, ms)) = card.comes {
        let (from_x, from_y) = around.spots.deck;
        let way = motion(ms).after(after).along(Curve::Settle);
        let from = place(from_x, from_y).above(card.above);
        node = node.motion(way).comes_from(from).fades_in();
    }
    let mut above = card.above;
    if is_pale {
        node = node.with(over().fill(veil()));
        // Not over the other card of the hand, which may count.
        above = above::PALE_CARD;
    }
    node.place(place(x, y).turned(card.degrees).above(above))
        .into()
}
