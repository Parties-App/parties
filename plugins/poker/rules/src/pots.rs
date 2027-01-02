//! Main pot and side pots.

use crate::seat::Seat;

/// Chips that some of the players can win. The first of several is the main
/// pot; each after it has fewer who can win it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Pot {
    pub chips: u64,
    /// Who can win it, from the left of the dealer.
    pub seats: Vec<Seat>,
}

/// What a player put in, without what lies in front of the seat.
pub(crate) struct Stake {
    pub seat: Seat,
    pub chips: u64,
    pub folded: bool,
}

/// The pots these stakes make. A player can win from each other only as much as
/// they put in themselves, so each pot goes up to what one of those still in
/// has put in. Chips of who folded stay in.
pub(crate) fn pots(stakes: &[Stake]) -> Vec<Pot> {
    let still_in = || stakes.iter().filter(|stake| !stake.folded);
    let mut tops: Vec<u64> = still_in()
        .map(|stake| stake.chips)
        .filter(|top| *top > 0)
        .collect();
    tops.sort_unstable();
    tops.dedup();

    let mut pots = Vec::with_capacity(tops.len());
    let mut from = 0;
    for top in tops {
        let chips = stakes
            .iter()
            .map(|stake| stake.chips.clamp(from, top) - from)
            .sum();
        let seats = still_in()
            .filter(|stake| stake.chips >= top)
            .map(|stake| stake.seat);
        pots.push(Pot {
            chips,
            seats: seats.collect(),
        });
        from = top;
    }
    // What somebody folded above all who are still in has nobody to match it.
    if let Some(last) = pots.last_mut() {
        last.chips += stakes
            .iter()
            .map(|stake| stake.chips.saturating_sub(from))
            .sum::<u64>();
    }
    pots
}

/// What each of `winners` gets of a pot, in their order: the same, and the
/// chips left over one each from the first.
pub(crate) fn shares(chips: u64, winners: u64) -> impl Iterator<Item = u64> {
    (0..winners).map(move |place| chips / winners + u64::from(place < chips % winners))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat(number: u8) -> Seat {
        Seat::new(number).unwrap()
    }

    /// Cannot come of a hand (who folds is matched by somebody who stays), but
    /// no chip may be lost if it did.
    #[test]
    fn chips_folded_above_everybody_stay_in_the_last_pot() {
        let stakes =
            [(0, 50, true), (1, 20, false), (2, 30, false)].map(|(number, chips, folded)| Stake {
                seat: seat(number),
                chips,
                folded,
            });
        assert_eq!(
            pots(&stakes),
            [
                Pot {
                    chips: 60,
                    seats: vec![seat(1), seat(2)]
                },
                Pot {
                    chips: 40,
                    seats: vec![seat(2)]
                },
            ]
        );
    }

    #[test]
    fn what_does_not_divide_goes_to_the_first() {
        assert_eq!(shares(11, 3).collect::<Vec<_>>(), [4, 4, 3]);
        assert_eq!(shares(12, 3).collect::<Vec<_>>(), [4, 4, 4]);
        assert_eq!(shares(2, 3).collect::<Vec<_>>(), [1, 1, 0]);
    }
}
