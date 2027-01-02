//! The table as a scene: the cloth, the seats around it, and the plate of the
//! own hand. Cards and chips are put on it by `cards` and `chips`.

use parties_plugin::client::build::{
    Align, Justify, TextAlign, TextRole, column, countdown, image, packed, place, row, scene,
    share, stack, text,
};
use parties_plugin::text::message;
use poker_rules::Seat;

use super::look::{Thing, above, ink, ivory, plate, plate_line, turn};
use super::moment::Moment;
use super::motion::Spot;
use super::names;
use super::place::{Point, SeatSpots, Spots, Which};
use super::{cards, chips, seats};
use crate::talk::{Press, Sitting};

/// The seats as they are around the table.
pub struct Around<'a> {
    pub moment: Moment<'a>,
    pub spots: &'a Spots,
    /// Clockwise, each at the place of the same number.
    pub seats: Vec<Seat>,
}

impl Around<'_> {
    /// Where a seat is. None for one that is not drawn.
    pub fn spot(&self, seat: Seat) -> Option<&SeatSpots> {
        let at = self.seats.iter().position(|one| *one == seat)?;
        self.spots.seats.get(at)
    }

    /// Whether this is the seat of the user.
    fn is_own(&self, seat: Seat) -> bool {
        self.moment.own().is_some_and(|own| own.seat == seat)
    }

    /// The lower edge of chips that lie there.
    pub fn chips_at(&self, spot: Spot) -> Option<Point> {
        match spot {
            Spot::Pot => Some(self.spots.pot),
            Spot::Bet(seat) => self.spot(seat).map(|spot| spot.bet),
            Spot::Plate(seat) if self.is_own(seat) && !self.spots.seat.has_own => {
                Some(self.spots.own_plate.0)
            }
            Spot::Plate(seat) => {
                let below = self.spots.seat.all.1 / 2.0;
                self.spot(seat).map(|spot| (spot.at.0, spot.at.1 + below))
            }
        }
    }

    pub fn big_blind(&self) -> u64 {
        let table = self.moment.table();
        table.map_or(self.moment.state.terms.blinds.big, |table| table.big_blind)
    }

    /// How wide the number of a bet can be without lying over another one.
    pub fn bet_width(&self) -> f32 {
        if self.spots.seat.plate.is_some() {
            90.0
        } else {
            self.spots.seat.all.0
        }
    }

    /// How much of that there is for sure, whatever the size of the page.
    pub fn bet_room(&self) -> f32 {
        self.bet_width() * LEAST_SCALE
    }
}

/// The smallest a scene is drawn with seats in a row. The client makes no text
/// smaller than it can be read, so that there is less room for it then.
pub const LEAST_SCALE: f32 = 0.83;

/// How many seats are drawn when some are free.
const SEATS_DRAWN: usize = 6;

/// The scene. `sits_down` makes what is pressed on a free seat, when one may.
pub fn scene_of(
    moment: Moment<'_>,
    which: Which,
    sits_down: Option<&dyn Fn(Seat) -> Press>,
) -> Thing {
    let sitting = moment.state.seats.len();
    let spots = which.spots(sitting, moment.own().is_some());
    let (most, has_free) = if sitting > SEATS_DRAWN {
        // Only for who can take one.
        (usize::MAX, moment.state.you.sit_down)
    } else {
        (SEATS_DRAWN, true)
    };
    let around = Around {
        moment,
        spots: &spots,
        seats: moment.seats(most, spots.has_free_seats && has_free),
    };
    let (width, height) = spots.size;
    scene(width, height)
        .key("table")
        .width(share(1.0))
        .height(share(1.0))
        .with_all(cloth(&spots))
        .with_all(all_seats(&around, sits_down))
        .with_all(cards::slots(&around))
        .with_all(cards::all(&around))
        .with_all(chips::all(&around))
        .with_all(own_plate(&around))
        // It lies on the corner of a plate, also of that one.
        .with_all(dealer(&around))
        .into()
}

fn cloth(spots: &Spots) -> Option<Thing> {
    let (name, (x, y), (width, height)) = spots.cloth?;
    let cloth = image(packed(name))
        .key("cloth")
        .width(width)
        .height(height)
        .place(place(x, y).above(above::CLOTH));
    Some(cloth.into())
}

fn all_seats<'a>(
    around: &'a Around<'_>,
    sits_down: Option<&'a dyn Fn(Seat) -> Press>,
) -> impl Iterator<Item = Thing> + 'a {
    let size = &around.spots.seat;
    around.seats.iter().filter_map(move |seat| {
        let at = around.spot(*seat)?.at;
        let drawn = match around.moment.sitting(*seat) {
            Some(_) if around.is_own(*seat) && !size.has_own => return None,
            Some(sitting) => {
                let (x, y) = seats::middle(at, size);
                let taken = seats::taken(&around.moment, sitting, size);
                taken.place(place(x, y).above(above::SEAT))
            }
            None => {
                let free = seats::free(*seat, size, sits_down.map(|press| press(*seat)));
                free.place(place(at.0, at.1).above(above::TO_PRESS))
            }
        };
        Some(drawn)
    })
}

/// The disc of the dealer, at the corner of the plate that is away from the
/// cards. The name of the seat says it too.
fn dealer(around: &Around<'_>) -> Option<Thing> {
    let moment = &around.moment;
    let mut all = moment.state.seats.iter();
    let dealer = all.find(|sitting| seats::is_dealer(moment, sitting))?;
    let size = &around.spots.seat;
    let (x, y) = if around.is_own(dealer.seat) && !size.has_own {
        let ((x, y), (width, height)) = around.spots.own_plate;
        (x - width / 2.0 - 2.0, y - height / 2.0 - 4.0)
    } else {
        let spot = around.spot(dealer.seat)?;
        let (width, height) = size.all;
        let low = match size.plate {
            Some(plate) => height / 2.0 - plate - 3.0,
            // Not over the name below the picture.
            None => size.picture - height / 2.0 - 10.0,
        };
        let side = if spot.cards.0 >= spot.at.0 { -1.0 } else { 1.0 };
        let far = match size.plate {
            Some(_) => width / 2.0 + 2.0,
            None => size.picture / 2.0,
        };
        // Some seats are at the edge of the scene.
        let edge = size.dealer / 2.0 + 1.0;
        let x = spot.at.0 + side * far;
        (x.clamp(edge, around.spots.size.0 - edge), spot.at.1 + low)
    };
    let letter = text("D").role(TextRole::Detail).ink(ink());
    let disc = stack()
        .key("dealer")
        .name("")
        .width(size.dealer)
        .height(size.dealer)
        .align(Align::Center)
        .justify(Justify::Center)
        .fill(ivory())
        .radius(size.dealer / 2.0)
        .with(letter)
        .place(place(x, y).above(above::WORDS));
    Some(disc.into())
}

/// At both sides of what is on the plate of the own hand.
const OWN_PADDING: f32 = 4.0;

/// What the user has in the hand, and how long they have. Where there is no own
/// seat it says what a seat would.
fn own_plate(around: &Around<'_>) -> Option<Thing> {
    let moment = &around.moment;
    let own = moment.own()?;
    let has_seat = around.spots.seat.has_own;
    let ((x, y), (width, height)) = around.spots.own_plate;
    let second = second_line(moment, own, has_seat, width - 2.0 * OWN_PADDING);
    // Alone it has the room of both.
    let lines = if second.is_some() {
        around.spots.own_lines
    } else {
        2
    };
    let hand = own_hand(moment, own, lines);
    if hand.is_none() && second.is_none() {
        return None;
    }
    let is_lit = moment.own_turn().is_some() || moment.won_by(own).is_some();
    let plate = column()
        .key("own")
        .width(width)
        .height(height)
        .paddings(0.0, OWN_PADDING, 0.0, OWN_PADDING)
        .align(Align::Center)
        .justify(Justify::Center)
        .fill(plate())
        .border(if is_lit { turn() } else { plate_line() })
        .radius(10.0)
        .with_all(hand)
        .with_all(second)
        .place(place(x, y).above(above::WORDS));
    Some(plate.into())
}

/// "A pair of queens". Not while cards are still to come that are in it, be they
/// those on the table or one's own.
fn own_hand(moment: &Moment<'_>, own: &Sitting, lines: u8) -> Option<Thing> {
    let view = moment.playing(own)?;
    let table = moment.table()?;
    let has = table.own.as_ref().filter(|_| !view.folded)?;
    let look = moment.look;
    let has_cards = !look.dealt.contains(&own.seat);
    let is_all_there = has_cards && look.board >= table.board.len() && look.fresh == 0;
    let words = is_all_there.then(|| {
        text(names::hand(has.called))
            .role(TextRole::Label)
            .ink(ivory())
            .lines(lines)
            .text_align(TextAlign::Center)
            .key("own hand")
    });
    words.map(Into::into)
}

fn second_line(moment: &Moment<'_>, own: &Sitting, has_seat: bool, width: f32) -> Option<Thing> {
    let is_turn = moment.own_turn().is_some();
    if has_seat {
        let time = moment.hand().filter(|_| is_turn)?.time;
        return Some(your_turn(&time));
    }
    Some(seats::in_one_line(moment, own, width))
}

/// "Your turn", and for how long.
pub fn your_turn(time: &parties_plugin::text::Timed) -> Thing {
    row()
        .gap(6.0)
        .align(Align::Center)
        .with(
            text(message("your-turn"))
                .role(TextRole::Strong)
                .ink(turn())
                .lines(1),
        )
        .with(countdown(time.end_ms).role(TextRole::Number).ink(turn()))
        .into()
}
