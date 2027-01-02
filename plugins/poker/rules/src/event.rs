//! What happens in a hand, in order.

use std::fmt;

use crate::best::Best;
use crate::card::Card;
use crate::hand::{Choices, Street};
use crate::pots::Pot;
use crate::seat::Seat;
use crate::view::Viewer;

/// One thing that happened, as one [`Viewer`] may know it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Event {
    /// A seat posts a blind, calls or raises: chips go from the stack to the
    /// place in front of the seat.
    Bet {
        seat: Seat,
        why: Why,
        /// How many chips go there now.
        chips: u64,
        /// How many lie there then.
        bet: u64,
        /// Nothing is left behind them.
        all_in: bool,
    },
    /// A seat is dealt one of its two cards.
    Dealt(Dealt),
    /// Somebody is next, and may do this.
    Next(Choices),
    Checked(Seat),
    Folded(Seat),
    /// What nobody called goes back to who bet it. It is not won.
    UncalledBack {
        seat: Seat,
        chips: u64,
    },
    /// All bets go from the seats into the pots, which are these now.
    Collected {
        pots: Vec<Pot>,
    },
    /// Cards come on the table: three, or one.
    OnTheTable {
        street: Street,
        cards: Vec<Card>,
    },
    /// A seat shows its cards at the showdown.
    Shown(Shown),
    /// A pot goes to who won it.
    Won(PotWon),
    /// The hand was given up; everybody has what they came with.
    BrokenOff,
}

/// A card on its way to a seat.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Dealt {
    pub seat: Seat,
    /// `None` for who may not know it.
    pub card: Option<Card>,
}

/// Not the card, which is for one seat and for no log.
impl fmt::Debug for Dealt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dealt")
            .field("seat", &self.seat)
            .finish_non_exhaustive()
    }
}

/// Why chips were bet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Why {
    SmallBlind,
    BigBlind,
    Call,
    /// Or the first bet of a street.
    Raise,
}

/// What a seat shows at the showdown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Shown {
    pub seat: Seat,
    pub cards: [Card; 2],
    /// With the cards on the table.
    pub best: Best,
}

/// Who got what of a pot.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PotWon {
    pub chips: u64,
    /// More than one when their hands are equal, from the left of the dealer.
    pub shares: Vec<Share>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Share {
    pub seat: Seat,
    pub chips: u64,
    /// The hand that won. `None` when all others folded: then nobody knows it.
    pub best: Option<Best>,
}

/// What one step of a [`Hand`](crate::Hand) brought about, with the cards that
/// were dealt. Secret: [`Hand::seen_by`](crate::Hand::seen_by) says what of it
/// somebody may know.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Happened(Vec<Step>);

#[derive(Clone, PartialEq, Eq)]
enum Step {
    Dealt { seat: Seat, card: Card },
    Open(Event),
}

/// As a watcher sees it.
impl fmt::Debug for Happened {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Happened")
            .field(&self.seen_by(Viewer::Watcher))
            .finish()
    }
}

impl Happened {
    /// Nothing: for who comes later and is told only how the hand stands.
    #[must_use]
    pub const fn nothing() -> Self {
        Self(Vec::new())
    }

    /// What happened next, after this.
    pub fn append(&mut self, mut next: Self) {
        self.0.append(&mut next.0);
    }

    /// Something everybody may know.
    pub(crate) fn push(&mut self, event: Event) {
        self.0.push(Step::Open(event));
    }

    pub(crate) fn push_dealt(&mut self, seat: Seat, card: Card) {
        self.0.push(Step::Dealt { seat, card });
    }

    pub(crate) fn seen_by(&self, viewer: Viewer) -> Vec<Event> {
        self.0
            .iter()
            .map(|step| match step {
                Step::Dealt { seat, card } => Event::Dealt(Dealt {
                    seat: *seat,
                    card: viewer.is(*seat).then_some(*card),
                }),
                Step::Open(event) => event.clone(),
            })
            .collect()
    }
}
