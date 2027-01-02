//! What a hand begins with.

use std::error::Error;
use std::fmt;

use crate::seat::{SEATS, Seat};

/// The most chips one player may have, and the most a blind may be: 2^53, up
/// to which a number of JavaScript, too, is exact. All nine together are far
/// from the end of a `u64`.
pub const MOST_CHIPS: u64 = 1 << 53;

/// Who plays the hand, and for what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    /// The chips of each seat; `None` for one that does not play this hand.
    pub stacks: [Option<u64>; SEATS],
    /// One of those who play.
    pub dealer: Seat,
    /// At least 1.
    pub small_blind: u64,
    /// At least the small blind. A blind may be more than a stack: who posts
    /// it is all in with what they have.
    pub big_blind: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupError {
    /// Fewer than two play.
    TooFewPlayers,
    /// Somebody plays with no chips.
    NoChips(Seat),
    /// More than [`MOST_CHIPS`].
    TooManyChips(Seat),
    /// The seat of the dealer does not play.
    DealerNotPlaying,
    /// The small blind is 0, or more than the big one, or that is more than
    /// [`MOST_CHIPS`].
    WrongBlinds,
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewPlayers => write!(f, "fewer than two players"),
            Self::NoChips(seat) => write!(f, "seat {} has no chips", seat.number()),
            Self::TooManyChips(seat) => write!(f, "seat {} has too many chips", seat.number()),
            Self::DealerNotPlaying => write!(f, "the dealer does not play"),
            Self::WrongBlinds => write!(f, "the blinds are not a small and a big one"),
        }
    }
}

impl Error for SetupError {}

impl Setup {
    /// Who plays with how much, from the left of the dealer, who is the last.
    pub(crate) fn players(&self) -> Result<Vec<(Seat, u64)>, SetupError> {
        let playing = |seat: Seat| self.stacks[seat.index()].map(|stack| (seat, stack));
        let players: Vec<_> = self.dealer.leftwards().filter_map(playing).collect();
        for &(seat, stack) in &players {
            match stack {
                0 => return Err(SetupError::NoChips(seat)),
                1..=MOST_CHIPS => {}
                _ => return Err(SetupError::TooManyChips(seat)),
            }
        }
        if players.len() < 2 {
            return Err(SetupError::TooFewPlayers);
        }
        if playing(self.dealer).is_none() {
            return Err(SetupError::DealerNotPlaying);
        }
        let blinds_fit = 0 < self.small_blind
            && self.small_blind <= self.big_blind
            && self.big_blind <= MOST_CHIPS;
        if !blinds_fit {
            return Err(SetupError::WrongBlinds);
        }
        Ok(players)
    }
}
