//! What things are called: amounts, times, cards and hands. The words are
//! those of `l10n/`; a figure is written here, because a message writes its
//! numbers without groups.

use parties_plugin::text::{Message, Text, Timed, message};
use poker_rules::{Called, Card, Rank, Suit};

/// 2,160.
pub fn grouped(chips: u64) -> String {
    let digits = chips.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// An amount as it is written where there is only so much room: all of it, or if
/// that would be cut so many thousands or millions, never more than there are.
/// `sign` stands before it. The name of a seat always says all of it.
pub fn fitting(sign: &str, chips: u64, width: f32) -> Text {
    let all = format!("{sign}{}", grouped(chips));
    let room = all
        .chars()
        .map(|one| if one == ',' { COMMA } else { DIGIT });
    if chips < 1_000 || room.sum::<f32>() <= width {
        return all.into();
    }
    let (words, one) = if chips < 1_000_000 {
        ("thousands", 1_000)
    } else {
        ("millions", 1_000_000)
    };
    let (whole, tenths) = (chips / one, chips % one * 10 / one);
    let amount = if whole < 100 && tenths > 0 {
        format!("{sign}{whole}.{tenths}")
    } else {
        format!("{sign}{}", grouped(whole))
    };
    message(words).text("chips", amount).into()
}

/// How wide a figure and a comma are at most in the smallest text of a page.
const DIGIT: f32 = 7.5;
const COMMA: f32 = 3.4;

/// What somebody won or lost, always with its sign: +2,160.
pub fn signed(chips: i64) -> String {
    let sign = match chips {
        0 => "",
        1.. => "+",
        _ => "\u{2212}",
    };
    format!("{sign}{}", grouped(chips.unsigned_abs()))
}

/// How long it is until then, as a clock of the client writes it: each second
/// is there until it is over.
pub fn time_left(time: &Timed, now_ms: u64) -> String {
    let now_ms = time.paused_at_ms.unwrap_or(now_ms);
    let seconds = time.end_ms.saturating_sub(now_ms).div_ceil(1_000);
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    match minutes / 60 {
        0 => format!("{minutes}:{seconds:02}"),
        hours => format!("{hours}:{:02}:{seconds:02}", minutes % 60),
    }
}

/// When [`time_left`] says something else. None when it does not any more.
pub fn next_second(time: &Timed, now_ms: u64) -> Option<u64> {
    let runs = time.paused_at_ms.is_none() && time.end_ms > now_ms;
    runs.then(|| now_ms + (time.end_ms - now_ms - 1) % 1_000 + 1)
}

/// The rank in the texts, and in front of it the letter it has in the name of a
/// file. A text chooses by a word only: a 9 in it is another thing than "9".
const fn rank(rank: Rank) -> (char, &'static str) {
    match rank {
        Rank::Two => ('2', "two"),
        Rank::Three => ('3', "three"),
        Rank::Four => ('4', "four"),
        Rank::Five => ('5', "five"),
        Rank::Six => ('6', "six"),
        Rank::Seven => ('7', "seven"),
        Rank::Eight => ('8', "eight"),
        Rank::Nine => ('9', "nine"),
        Rank::Ten => ('t', "ten"),
        Rank::Jack => ('j', "jack"),
        Rank::Queen => ('q', "queen"),
        Rank::King => ('k', "king"),
        Rank::Ace => ('a', "ace"),
    }
}

/// `qc`: of the picture and of the name of a card.
fn card(card: Card) -> String {
    let suit = match card.suit {
        Suit::Clubs => "c",
        Suit::Diamonds => "d",
        Suit::Hearts => "h",
        Suit::Spades => "s",
    };
    format!("{}{suit}", rank(card.rank).0)
}

pub fn card_picture(shown: Card) -> String {
    format!("cards/{}.png", card(shown))
}

/// "Queen of clubs".
pub fn card_name(shown: Card) -> Text {
    message(format!("card-{}", card(shown))).into()
}

/// "Full house, queens and nines".
pub fn hand(called: Called) -> Message {
    hand_in("hand", called)
}

/// A message that has the name of a hand in it, as `{ hand }`.
pub fn hand_in(id: impl Into<String>, called: Called) -> Message {
    let (hand, high, low) = match called {
        Called::HighCard(high) => ("high-card", high, high),
        Called::Pair(pair) => ("pair", pair, pair),
        Called::TwoPairs { high, low } => ("two-pairs", high, low),
        Called::Three(three) => ("three", three, three),
        Called::Straight { to } => ("straight", to, to),
        Called::Flush { high } => ("flush", high, high),
        Called::FullHouse { three, pair } => ("full-house", three, pair),
        Called::Four(four) => ("four", four, four),
        Called::StraightFlush { to } => ("straight-flush", to, to),
    };
    message(id)
        .text("hand", hand)
        .text("high", rank(high).1)
        .text("low", rank(low).1)
}
