//! The deck and how it is shuffled.

use std::error::Error;
use std::fmt;

use crate::card::Card;

/// How often one card is drawn for again before the bytes are taken for not
/// random. A byte has to be thrown away with at most 48 of its 256 values, so
/// with random ones this happens once in 2^154 draws.
const MOST_TRIES: usize = 64;

/// All 52 cards in the order in which they are dealt. Secret.
#[derive(Clone, PartialEq, Eq)]
pub struct Deck([Card; 52]);

/// The bytes given for the shuffle cannot be random: [`Deck::shuffled`] threw
/// away every one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadRandomness;

impl fmt::Display for BadRandomness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the random bytes for the shuffle are not random")
    }
}

impl Error for BadRandomness {}

/// Not the cards: a deck is never to be read in a log.
impl fmt::Debug for Deck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Deck").finish_non_exhaustive()
    }
}

impl Deck {
    /// A shuffled deck; each order is equally likely when each byte is.
    ///
    /// `fill` fills what it is given with random bytes. It is asked for one
    /// byte at a time: 51 of them, and one more for each that had to be thrown
    /// away, which are two or three in a deck.
    pub fn shuffled(fill: impl FnMut(&mut [u8])) -> Result<Self, BadRandomness> {
        let mut cards = Card::ALL;
        shuffle(&mut cards, fill)?;
        Ok(Self(cards))
    }

    /// A deck in a known order, for tests and for hands that are played again.
    /// `None` when a card is in it twice.
    #[must_use]
    pub fn in_order(cards: [Card; 52]) -> Option<Self> {
        let mut sorted = cards;
        sorted.sort_unstable();
        (sorted == Card::ALL).then_some(Self(cards))
    }

    pub(crate) fn cards(&self) -> &[Card; 52] {
        &self.0
    }
}

/// The shuffle of Fisher and Yates, for at most 256 things: the last place gets
/// one of all, the place before it one of the rest, and so on.
fn shuffle<T>(things: &mut [T], mut fill: impl FnMut(&mut [u8])) -> Result<(), BadRandomness> {
    for last in (1..things.len()).rev() {
        things.swap(last, draw(last + 1, &mut fill)?);
    }
    Ok(())
}

/// One of the numbers below `count`, each equally likely. The values of a byte
/// that are left over when they are dealt out evenly are thrown away: a plain
/// remainder would make the low numbers more likely.
fn draw(count: usize, fill: &mut impl FnMut(&mut [u8])) -> Result<usize, BadRandomness> {
    const VALUES: usize = 256;
    let even = VALUES - VALUES % count;
    for _ in 0..MOST_TRIES {
        let mut byte = [0];
        fill(&mut byte);
        let value = usize::from(byte[0]);
        if value < even {
            return Ok(value % count);
        }
    }
    Err(BadRandomness)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// Each number a card is drawn with comes from equally many values of the
    /// byte, and no value is asked for again that need not be.
    #[test]
    fn every_number_has_equally_many_bytes() {
        for count in 2..=52_usize {
            let mut times = vec![0; count];
            for value in 0..=255_u8 {
                // What is thrown away is answered with a 0 that is counted out.
                let mut asked = 0;
                let drawn = draw(count, &mut |bytes| {
                    bytes[0] = if asked == 0 { value } else { 0 };
                    asked += 1;
                });
                if asked == 1 {
                    times[drawn.unwrap()] += 1;
                }
            }
            assert_eq!(times, vec![256 / count; count], "of {count}");
        }
    }

    /// Every way the draws can go leads to another order, and all orders are
    /// reached: so they are as likely as the draws.
    #[test]
    fn every_order_comes_from_one_way_to_draw() {
        let mut orders = HashMap::new();
        for way in 0..120_u8 {
            // The draws among 5, 4, 3 and 2.
            let mut draws = [way % 5, way / 5 % 4, way / 20 % 3, way / 60].into_iter();
            let mut things = [0, 1, 2, 3, 4];
            shuffle(&mut things, |bytes| bytes[0] = draws.next().unwrap()).unwrap();
            *orders.entry(things).or_insert(0) += 1;
        }
        assert_eq!(orders.len(), 120);
        assert!(orders.values().all(|times| *times == 1));
    }

    #[test]
    fn a_shuffle_asks_for_one_byte_a_card_and_for_those_it_throws_away() {
        let mut asked = 0;
        Deck::shuffled(|bytes| {
            asked += bytes.len();
            bytes.fill(0);
        })
        .unwrap();
        assert_eq!(asked, 51);

        // 255 is thrown away but where the cards left go evenly into the 256
        // values, which 2, 4, 8, 16 and 32 do; then the 0 after it is taken.
        let bytes: Vec<u8> = (2..=52_u8)
            .rev()
            .flat_map(|left| {
                if left.is_power_of_two() {
                    vec![255]
                } else {
                    vec![255, 0]
                }
            })
            .collect();
        assert_eq!(bytes.len(), 51 + 46);
        let mut bytes = bytes.into_iter();
        Deck::shuffled(|into| into[0] = bytes.next().unwrap()).unwrap();
        assert_eq!(bytes.next(), None);
    }

    #[test]
    fn what_is_not_random_is_an_error_and_not_a_wait() {
        let mut asked = 0;
        let deck = Deck::shuffled(|bytes| {
            asked += bytes.len();
            bytes.fill(255);
        });
        assert_eq!(deck, Err(BadRandomness));
        assert_eq!(asked, MOST_TRIES);
    }

    #[test]
    fn a_deck_has_every_card_once() {
        let mut cards = Card::ALL;
        cards.reverse();
        assert!(Deck::in_order(cards).is_some());
        cards[7] = cards[8];
        assert_eq!(Deck::in_order(cards), None);

        let mut value = 0_u8;
        let shuffled = Deck::shuffled(|bytes| {
            value = value.wrapping_mul(5).wrapping_add(77);
            bytes[0] = value;
        });
        assert!(Deck::in_order(*shuffled.unwrap().cards()).is_some());
    }
}
