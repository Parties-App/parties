//! Where the cards come from.

use poker_rules::{BadRandomness, Deck};

/// How many random bytes are asked for at once. A deck takes 51, and two or
/// three more for those it throws away.
const AT_ONCE: usize = 64;

/// Gives a deck for every hand.
pub trait Dealer: Default + 'static {
    /// `fill` fills with random bytes of the system.
    fn deck(&mut self, fill: &mut dyn FnMut(&mut [u8])) -> Result<Deck, BadRandomness>;
}

/// Shuffled with random bytes of the system.
#[derive(Default)]
pub struct Shuffled;

impl Dealer for Shuffled {
    /// The bytes that are left are for no other hand.
    fn deck(&mut self, fill: &mut dyn FnMut(&mut [u8])) -> Result<Deck, BadRandomness> {
        let mut bytes = [0; AT_ONCE];
        let mut used = AT_ONCE;
        Deck::shuffled(|places| {
            for place in places {
                if used == AT_ONCE {
                    fill(&mut bytes);
                    used = 0;
                }
                *place = bytes[used];
                used += 1;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each time it is a call out of the sandbox.
    #[test]
    fn a_deck_takes_its_random_bytes_in_one_piece_or_two() {
        let mut value = 0_u8;
        let mut pieces = Vec::new();
        let mut fill = |bytes: &mut [u8]| {
            pieces.push(bytes.len());
            bytes.fill_with(|| {
                value = value.wrapping_mul(5).wrapping_add(77);
                value
            });
        };
        let first = Shuffled.deck(&mut fill).expect("random enough");
        let second = Shuffled.deck(&mut fill).expect("random enough");
        assert!(first != second);
        assert!((2..=4).contains(&pieces.len()), "{pieces:?}");
        assert!(pieces.iter().all(|piece| *piece == AT_ONCE));
    }
}
