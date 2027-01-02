//! The chips: the bets in front of the seats, the pot, and what is on its way.
//! What they are worth is said by the number beside them and by no colour.

use parties_plugin::client::build::{
    Align, Justify, Place, TextAlign, TextRole, column, image, motion, packed, place, text,
};
use parties_plugin::text::message;
use poker_rules::Seat;

use super::look::{Thing, above, ivory, ivory_quiet};
use super::motion::{Pile, Spot};
use super::names::{fitting, grouped};
use super::place::Point;
use super::table::Around;

/// How far below the chips the middle of their number is.
const NUMBER_BELOW: f32 = 11.0;

/// The picture of so many chips, and how large it is. It goes by the big blind,
/// for that grows.
pub fn picture(chips: u64, big_blind: u64) -> (&'static str, Point) {
    match chips.div_ceil(big_blind.max(1)) {
        0..=1 => ("chips-single.png", (30.0, 30.0)),
        2..=5 => ("chips-small.png", (30.0, 40.0)),
        6..=25 => ("chips-middle.png", (60.0, 40.0)),
        _ => ("chips-large.png", (90.0, 48.0)),
    }
}

/// The pot and the bets, with their numbers.
pub fn all(around: &Around<'_>) -> Vec<Thing> {
    let look = around.moment.look;
    let mut all = Vec::new();
    if look.pot > 0 {
        let pile = Standing::of(look.pot, around, (f32::INFINITY, f32::INFINITY));
        let chips = pile.drawn("pot chips".to_owned());
        all.push(chips.place(pile.at(around.spots.pot)));
        all.push(pot(around, look.pot));
    }
    all.extend(look.piles.iter().filter_map(|pile| moving(around, pile)));
    let bets = around.seats.iter();
    all.extend(bets.filter_map(|seat| bet(around, *seat)));
    all
}

/// `None` where nobody is seen: a pile to somebody who left is not drawn.
fn moving(around: &Around<'_>, pile: &Pile) -> Option<Thing> {
    let at = around.chips_at(pile.at)?;
    let from = pile.from.and_then(|from| around.chips_at(from));
    // The largest would lie over the cards and over its neighbours. Only the pot
    // has the room for it.
    let stands = Standing::of(pile.chips, around, around.spots.seat.bet);
    let mut node = stands.drawn(format!("pile {}", pile.number));
    if pile.ms > 0 {
        node = node.motion(motion(pile.ms));
    }
    if let Some(from) = from {
        node = node.comes_from(stands.at(from));
    }
    Some(node.place(stands.at(at)))
}

/// A pile, and how large it is drawn.
struct Standing {
    picture: &'static str,
    width: f32,
    height: f32,
}

impl Standing {
    fn of(chips: u64, around: &Around<'_>, most: Point) -> Self {
        let (picture, (width, height)) = picture(chips, around.big_blind());
        let scale = around.spots.chips.min(most.0 / width).min(most.1 / height);
        Self {
            picture,
            width: width * scale,
            height: height * scale,
        }
    }

    fn drawn(&self, key: String) -> Thing {
        image(packed(self.picture))
            .key(key)
            .width(self.width)
            .height(self.height)
            .into()
    }

    /// All stand on their lower edge, whatever pile it is.
    fn at(&self, (x, low): Point) -> Place {
        place(x, low - self.height / 2.0).above(above::CHIPS)
    }
}

/// The number of a bet. Whoever does not see it hears it with the seat.
fn bet(around: &Around<'_>, seat: Seat) -> Option<Thing> {
    let mut piles = around.moment.look.piles.iter();
    let last = piles.rfind(|pile| pile.at == Spot::Bet(seat))?;
    let (x, low) = around.chips_at(last.at)?;
    let words = text(fitting("", last.chips, around.bet_room()))
        .role(TextRole::Detail)
        .ink(ivory())
        .lines(1)
        .text_align(TextAlign::Center)
        .key(format!("bet {}", seat.number()))
        .name("")
        .width(around.bet_width())
        .place(place(x, low + NUMBER_BELOW).above(above::WORDS));
    Some(words.into())
}

fn pot(around: &Around<'_>, chips: u64) -> Thing {
    let ((x, y), (width, height)) = around.spots.pot_words;
    // Beside the chips, or below them.
    let is_beside = x - width / 2.0 >= around.spots.pot.0;
    let align = if is_beside {
        Align::Start
    } else {
        Align::Center
    };
    let amount = grouped(chips);
    column()
        .key("pot")
        .name(message("pot-of").text("chips", amount.clone()))
        .width(width)
        .height(height)
        .align(align)
        .justify(Justify::Center)
        .with(
            text(message("pot"))
                .role(TextRole::Detail)
                .ink(ivory_quiet())
                .lines(1),
        )
        .with(text(amount).role(TextRole::Strong).ink(ivory()).lines(1))
        .place(place(x, y).above(above::WORDS))
        .into()
}
