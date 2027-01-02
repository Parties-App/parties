//! Which five cards count, what they are called and which hand is worth more.

use crate::card::{Card, Rank, Suit};

/// What a hand is called, from the lowest to the highest. The texts are those
/// of whoever shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Called {
    HighCard(Rank),
    Pair(Rank),
    TwoPairs {
        high: Rank,
        low: Rank,
    },
    Three(Rank),
    /// With the highest card; the ace in front of the two counts as the lowest,
    /// so that one goes to the five.
    Straight {
        to: Rank,
    },
    Flush {
        high: Rank,
    },
    FullHouse {
        three: Rank,
        pair: Rank,
    },
    Four(Rank),
    /// To the ace it is what some call a royal flush.
    StraightFlush {
        to: Rank,
    },
}

/// What a hand is worth against another. Hands that share a pot are equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Strength {
    called: Called,
    /// Of the five, in the order in which they decide.
    ranks: [Rank; 5],
}

/// The best five of a player's cards. Two of them are compared by their
/// [`Best::strength`]: equal hands can be of different cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Best {
    pub called: Called,
    /// The five that count, in the order in which they decide: what makes the
    /// hand first, then the rest from the highest.
    pub cards: [Card; 5],
}

impl Best {
    /// The best hand of five to seven cards. `None` for another number of them
    /// and when one is there twice.
    #[must_use]
    pub fn of(cards: &[Card]) -> Option<Self> {
        let set = CardSet::of(cards);
        let fits = (5..=7).contains(&cards.len()) && set.len() == cards.len();
        fits.then(|| set.best())
    }

    /// That of a player when all five are on the table.
    pub(crate) fn at_showdown(own: [Card; 2], board: [Card; 5]) -> Self {
        let [a, b] = own;
        let [c, d, e, f, g] = board;
        CardSet::of(&[a, b, c, d, e, f, g]).best()
    }

    #[must_use]
    pub fn strength(&self) -> Strength {
        Strength {
            called: self.called,
            ranks: self.cards.map(|card| card.rank),
        }
    }

    fn new(called: Called, cards: impl Iterator<Item = Card>) -> Self {
        let mut five = [Card::ALL[0]; 5];
        for (place, card) in five.iter_mut().zip(cards) {
            *place = card;
        }
        Self {
            called,
            cards: five,
        }
    }
}

impl Called {
    /// What a player has before there is anything on the table.
    pub(crate) fn of_two([a, b]: [Card; 2]) -> Self {
        if a.rank == b.rank {
            Self::Pair(a.rank)
        } else {
            Self::HighCard(a.rank.max(b.rank))
        }
    }
}

/// Some of the ranks, a bit for each.
type Ranks = u16;

fn bit(rank: Rank) -> Ranks {
    1 << rank as u32
}

fn highest(ranks: Ranks) -> Option<Rank> {
    Rank::ALL.get(ranks.checked_ilog2()? as usize).copied()
}

/// The highest card of the highest straight in them.
fn straight_to(ranks: Ranks) -> Option<Rank> {
    // One up, and the ace below the two as well.
    let line = ranks << 1 | ranks >> Rank::Ace as u32;
    let fifth_in_a_row = line & line << 1 & line << 2 & line << 3 & line << 4;
    highest(fifth_in_a_row >> 1)
}

/// The ranks of each suit.
#[derive(Clone, Copy)]
struct CardSet([Ranks; 4]);

impl CardSet {
    fn of(cards: &[Card]) -> Self {
        let mut suits = [0; 4];
        for card in cards {
            suits[card.suit as usize] |= bit(card.rank);
        }
        Self(suits)
    }

    fn len(self) -> usize {
        self.0.iter().map(|ranks| ranks.count_ones() as usize).sum()
    }

    fn only(self, suit: Suit) -> Self {
        let mut suits = [0; 4];
        suits[suit as usize] = self.0[suit as usize];
        Self(suits)
    }

    /// The ranks of which there is at least one, two, three and four.
    fn times(self) -> [Ranks; 4] {
        let mut times = [0; 4];
        for mut ranks in self.0 {
            for there in &mut times {
                // What is there already is there once more.
                let again = *there & ranks;
                *there |= ranks;
                ranks = again;
            }
        }
        times
    }

    /// The cards of these ranks, from the highest.
    fn in_ranks(self, ranks: Ranks) -> impl Iterator<Item = Card> {
        Rank::ALL
            .into_iter()
            .rev()
            .filter(move |rank| ranks & bit(*rank) != 0)
            .flat_map(move |rank| {
                let there = move |suit: &Suit| self.0[*suit as usize] & bit(rank) != 0;
                Suit::ALL
                    .into_iter()
                    .filter(there)
                    .map(move |suit| Card { rank, suit })
            })
    }

    /// The cards of one rank, and after them the highest of the others.
    fn of_rank_first(self, rank: Rank) -> impl Iterator<Item = Card> {
        self.in_ranks(bit(rank)).chain(self.in_ranks(!bit(rank)))
    }

    /// A card of each rank of the straight, from its highest.
    fn straight(self, to: Rank) -> impl Iterator<Item = Card> {
        let places = Rank::ALL.len();
        (0..5).flat_map(move |below| {
            let rank = Rank::ALL[(to as usize + places - below) % places];
            self.in_ranks(bit(rank)).take(1)
        })
    }

    /// Of at least five cards, of which only one suit can have five.
    fn best(self) -> Best {
        let flush = Suit::ALL
            .into_iter()
            .map(|suit| self.only(suit))
            .find(|suited| suited.len() >= 5);
        let [once, twice, three_times, four_times] = self.times();

        if let Some(suited) = flush
            && let Some(to) = straight_to(suited.times()[0])
        {
            return Best::new(Called::StraightFlush { to }, suited.straight(to));
        }
        if let Some(rank) = highest(four_times) {
            return Best::new(Called::Four(rank), self.of_rank_first(rank));
        }
        let three = highest(three_times);
        if let Some(three) = three
            && let Some(pair) = highest(twice & !bit(three))
        {
            let cards = self.in_ranks(bit(three)).chain(self.in_ranks(bit(pair)));
            return Best::new(Called::FullHouse { three, pair }, cards);
        }
        if let Some(suited) = flush
            && let Some(high) = highest(suited.times()[0])
        {
            return Best::new(Called::Flush { high }, suited.in_ranks(Ranks::MAX));
        }
        if let Some(to) = straight_to(once) {
            return Best::new(Called::Straight { to }, self.straight(to));
        }
        if let Some(rank) = three {
            return Best::new(Called::Three(rank), self.of_rank_first(rank));
        }
        let Some(high) = highest(twice) else {
            let high = highest(once).unwrap_or(Rank::Two);
            return Best::new(Called::HighCard(high), self.in_ranks(once));
        };
        let Some(low) = highest(twice & !bit(high)) else {
            return Best::new(Called::Pair(high), self.of_rank_first(high));
        };
        let pairs = bit(high) | bit(low);
        let cards = self.in_ranks(pairs).chain(self.in_ranks(!pairs));
        Best::new(Called::TwoPairs { high, low }, cards)
    }
}
