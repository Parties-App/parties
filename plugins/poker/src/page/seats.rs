//! A seat: who sits there with how much, and what became of them.

use parties_plugin::client::build::{
    Align, Justify, TextAlign, TextRole, avatar, button, column, countdown, icon, left, progress,
    row, stack, text,
};
use parties_plugin::text::{Message, Timed, message};
use poker_rules::Seat;

use super::Act;
use super::look::{
    AWAY, Thing, ivory, ivory_quiet, plate, plate_line, slot, slot_line, turn, who, won,
};
use super::moment::Moment;
use super::names::{grouped, time_left};
use super::place::{Point, SeatSize};
use crate::talk::{self, Sitting};

/// What a seat says of who sits there, in place of their chips. The first that
/// holds is said.
#[derive(Clone, Copy)]
enum Says {
    Won(u64),
    AllIn,
    Away(Timed),
    NoChips(Timed),
    Chips(u64),
}

fn says(moment: &Moment<'_>, sitting: &Sitting) -> Says {
    let chips = moment.chips(sitting);
    if let Some(chips) = moment.won_by(sitting) {
        return Says::Won(chips);
    }
    if moment.is_all_in(sitting) {
        return Says::AllIn;
    }
    match (sitting.away, sitting.out) {
        (Some(away), _) => Says::Away(away.kept),
        (None, Some(kept)) if chips == 0 => Says::NoChips(kept),
        _ => Says::Chips(chips),
    }
}

fn is_folded(moment: &Moment<'_>, sitting: &Sitting) -> bool {
    moment.playing(sitting).is_some_and(|view| view.folded)
}

fn is_next(moment: &Moment<'_>, sitting: &Sitting) -> bool {
    let next = moment.next();
    next.is_some_and(|(choices, _)| choices.seat == sitting.seat)
}

pub fn is_dealer(moment: &Moment<'_>, sitting: &Sitting) -> bool {
    let table = moment.table();
    moment.playing(sitting).is_some() && table.is_some_and(|table| table.dealer == sitting.seat)
}

/// "Frost, 3,160 chips, bet 360, next": all that is to be seen of a seat.
pub fn name(moment: &Moment<'_>, sitting: &Sitting) -> Message {
    let chips = moment.chips(sitting);
    let bet = moment.playing(sitting).map_or(0, |view| view.bet);
    let (state, amount) = match says(moment, sitting) {
        Says::Won(chips) => ("won", chips),
        _ if is_folded(moment, sitting) => ("folded", 0),
        _ if is_next(moment, sitting) => ("next", 0),
        Says::AllIn => ("all-in", 0),
        Says::Away(_) => ("away", 0),
        Says::NoChips(_) | Says::Chips(_) => ("plays", 0),
    };
    let dealer = if is_dealer(moment, sitting) {
        "yes"
    } else {
        "no"
    };
    message("seat")
        .member("who", sitting.member)
        .number("count", chips)
        .text("chips", grouped(chips))
        .number("bets", bet)
        .text("bet", grouped(bet))
        .text("dealer", dealer)
        .text("state", state)
        .text("won", grouped(amount))
}

/// A seat that is taken, without its cards and its bet.
pub fn taken(moment: &Moment<'_>, sitting: &Sitting, size: &SeatSize) -> Thing {
    let (width, height) = size.all;
    let over = (size.ring - size.picture) / 2.0;
    let high = height + over;
    let below = match size.plate {
        Some(plate_height) => plated(moment, sitting, (width, plate_height)),
        None => column()
            .align(Align::Center)
            .with_all(lines(moment, sitting, (width, TextRole::Detail)))
            .into(),
    };
    stack()
        .key(seat_key(sitting.seat))
        .name(name(moment, sitting))
        .width(width)
        .height(high)
        .align(Align::Center)
        .with(picture(moment, sitting, size))
        .with(
            column()
                .width(width)
                .height(high)
                .justify(Justify::End)
                .with(below),
        )
        .into()
}

/// Where the middle of a seat is that has the ring over its upper edge.
pub fn middle((x, y): Point, size: &SeatSize) -> Point {
    (x, y - (size.ring - size.picture) / 4.0)
}

pub fn seat_key(seat: Seat) -> String {
    format!("seat {}", seat.number())
}

fn picture(moment: &Moment<'_>, sitting: &Sitting, size: &SeatSize) -> Thing {
    let is_folded = is_folded(moment, sitting);
    let is_pale = is_folded || sitting.away.is_some();
    let of_member = avatar(sitting.member)
        .width(size.picture)
        .height(size.picture)
        .opacity(if is_pale { AWAY } else { 1.0 });
    let time = moment.hand().filter(|_| is_next(moment, sitting));
    let ring = time.map(|hand| {
        progress("", left(hand.time))
            .ring()
            .name("")
            .ink(turn())
            .width(size.ring)
            .height(size.ring)
    });
    let folded = is_folded.then(|| {
        text(message("seat-folded"))
            .role(TextRole::Label)
            .ink(ivory())
            .lines(1)
    });
    stack()
        .width(size.ring)
        .height(size.ring)
        .align(Align::Center)
        .justify(Justify::Center)
        .with(of_member)
        .with_all(ring)
        .with_all(folded)
        .into()
}

fn plated(moment: &Moment<'_>, sitting: &Sitting, (width, height): Point) -> Thing {
    let has_won = matches!(says(moment, sitting), Says::Won(_));
    column()
        .width(width)
        .height(height)
        .paddings(0.0, 6.0, 0.0, 6.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .fill(plate())
        .border(if has_won { turn() } else { plate_line() })
        .radius(10.0)
        .with_all(lines(moment, sitting, (width - 12.0, TextRole::Label)))
        .into()
}

/// The seat of the user where it is no picture: their chips, or what there is to
/// say in place of them. It is called as a seat is.
pub fn in_one_line(moment: &Moment<'_>, sitting: &Sitting) -> Thing {
    let [_, says] = lines(moment, sitting, (160.0, TextRole::Label));
    row()
        .key(seat_key(sitting.seat))
        .name(name(moment, sitting))
        .justify(Justify::Center)
        .with(says)
        .into()
}

/// The name, and below it what there is to say.
fn lines(moment: &Moment<'_>, sitting: &Sitting, (width, role): (f32, TextRole)) -> [Thing; 2] {
    let line = |words, role, ink| {
        text::<Act>(words)
            .role(role)
            .ink(ink)
            .lines(1)
            .text_align(TextAlign::Center)
            .width(width)
            .into()
    };
    let detail = TextRole::Detail;
    let says = match says(moment, sitting) {
        Says::Won(chips) => line(format!("+{}", grouped(chips)).into(), detail, won()),
        Says::AllIn => line(message("seat-all-in").into(), detail, turn()),
        Says::Away(kept) => kept_for("seat-away", kept, moment.now_ms),
        Says::NoChips(kept) => kept_for("seat-no-chips", kept, moment.now_ms),
        Says::Chips(chips) => line(grouped(chips).into(), detail, ivory_quiet()),
    };
    [line(who(sitting.member), role, ivory()), says]
}

/// For how long a seat is kept. A clock cannot stand still, so then the time is
/// a text.
fn kept_for(words: &str, kept: Timed, now_ms: u64) -> Thing {
    let time: Thing = if kept.paused_at_ms.is_some() {
        let time = time_left(&kept, now_ms);
        text(time)
            .role(TextRole::Detail)
            .ink(ivory_quiet())
            .lines(1)
            .into()
    } else {
        countdown(kept.end_ms)
            .role(TextRole::Detail)
            .ink(ivory_quiet())
            .into()
    };
    row()
        .gap(4.0)
        .justify(Justify::Center)
        .with(
            text(message(words))
                .role(TextRole::Detail)
                .ink(ivory_quiet())
                .lines(1),
        )
        .with(time)
        .into()
}

/// A seat nobody has. `sits_down` is what it takes to sit there.
pub fn free(seat: Seat, size: &SeatSize, sits_down: Option<talk::Press>) -> Thing {
    let (width, height) = size.all;
    let mut disc = stack()
        .width(size.picture)
        .height(size.picture)
        .align(Align::Center)
        .justify(Justify::Center)
        .fill(slot())
        .border(slot_line())
        .radius(size.picture / 2.0);
    let seat_place = column()
        .key(seat_key(seat))
        .width(width)
        .height(height)
        .gap(8.0)
        .align(Align::Center);
    let Some(press) = sits_down else {
        let words = text(message("seat-free"));
        disc = disc.with(words.role(TextRole::Detail).ink(ivory_quiet()));
        return seat_place.with(disc).into();
    };
    let plus = icon("plus").ink(ivory_quiet()).width(20.0).height(20.0);
    let number = seat.number() + 1;
    let sits_down = button(message("sit-down"), Act::Press(press))
        .key(format!("sit {}", seat.number()))
        .name(message("sit-down-at").number("seat", number))
        .height(28.0);
    seat_place.with(disc.with(plus)).with(sits_down).into()
}
