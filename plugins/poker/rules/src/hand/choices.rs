//! What whoever is next may do.

use std::error::Error;
use std::fmt;

use super::Hand;
use crate::seat::Seat;

/// What somebody does when they are next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Action {
    Fold,
    Check,
    /// Puts in [`Choices::call`], which can be all that is left.
    Call,
    /// Bets so much that this lies in front of the seat in all. Also the first
    /// bet of a street, and all in with more than a call.
    RaiseTo(u64),
}

/// Who is next, and what they may do. They may always fold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Choices {
    pub seat: Seat,
    /// The chips a call puts in; 0 when it is a check. Less than what was bet
    /// when it takes all they have.
    pub call: u64,
    pub raise: Raise,
}

/// Whether and how far somebody may raise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Raise {
    /// Not at all.
    No,
    /// Only all in, which is this in front of the seat: no more than the least
    /// raise.
    AllIn { to: u64 },
    /// So much in front of the seat.
    Between {
        least: u64,
        /// All in.
        most: u64,
        /// A raise by half of what the pot is after a call, bets included;
        /// never less than the least or more than the most.
        half_pot: u64,
    },
}

/// Why something may not be done. Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActError {
    HandOver,
    /// This seat is next, and not who acted.
    NotNext {
        next: Seat,
    },
    /// There are so many chips to call.
    CannotCheck {
        call: u64,
    },
    NothingToCall,
    /// No raise is open to them.
    CannotRaise,
    /// A raise goes to no less and no more than this.
    RaiseOutOfRange {
        least: u64,
        most: u64,
    },
}

impl fmt::Display for ActError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HandOver => write!(f, "the hand is over"),
            Self::NotNext { next } => write!(f, "seat {} is next", next.number()),
            Self::CannotCheck { call } => write!(f, "there are {call} chips to call"),
            Self::NothingToCall => write!(f, "there is nothing to call"),
            Self::CannotRaise => write!(f, "no raise is open"),
            Self::RaiseOutOfRange { least, most } => {
                write!(f, "a raise goes to {least} at least and to {most} at most")
            }
        }
    }
}

impl Error for ActError {}

impl Choices {
    /// Whether `seat` may do this.
    pub(super) fn check(&self, seat: Seat, action: Action) -> Result<(), ActError> {
        if seat != self.seat {
            return Err(ActError::NotNext { next: self.seat });
        }
        match action {
            Action::Check if self.call > 0 => Err(ActError::CannotCheck { call: self.call }),
            Action::Call if self.call == 0 => Err(ActError::NothingToCall),
            Action::RaiseTo(to) => self.raise.check(to),
            Action::Fold | Action::Check | Action::Call => Ok(()),
        }
    }
}

impl Raise {
    fn check(self, to: u64) -> Result<(), ActError> {
        let (least, most) = match self {
            Self::No => return Err(ActError::CannotRaise),
            Self::AllIn { to } => (to, to),
            Self::Between { least, most, .. } => (least, most),
        };
        if (least..=most).contains(&to) {
            Ok(())
        } else {
            Err(ActError::RaiseOutOfRange { least, most })
        }
    }
}

impl Hand {
    pub(crate) fn choices_of(&self, place: usize) -> Choices {
        let player = &self.players[place];
        let missing = self.to_match(place).saturating_sub(player.bet);
        Choices {
            seat: player.seat,
            call: missing.min(player.stack),
            raise: self.raise_of(place, missing),
        }
    }

    fn raise_of(&self, place: usize, missing: u64) -> Raise {
        let player = &self.players[place];
        // Who has acted may raise again only when they face a full raise since
        // then, be it of several short all-ins.
        let open = !player.acted || missing >= self.full_raise;
        if !open || player.stack <= missing || !self.others_can_bet(place) {
            return Raise::No;
        }
        let matched = player.bet + missing;
        let least = matched + self.full_raise;
        let most = player.bet + player.stack;
        if most <= least {
            return Raise::AllIn { to: most };
        }
        let in_play: u64 = self
            .players
            .iter()
            .map(|player| player.in_pots + player.bet)
            .sum();
        let half_pot = (matched + (in_play + missing) / 2).clamp(least, most);
        Raise::Between {
            least,
            most,
            half_pot,
        }
    }
}
