//! The places at the table.

/// How many places a table has.
pub const SEATS: usize = 9;

/// A place at the table, 0 to 8. The next to the left, which is the next to
/// act, has the next number; after 8 comes 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "u8", into = "u8"))]
pub struct Seat(u8);

impl Seat {
    /// `None` for a number the table does not have.
    #[must_use]
    pub const fn new(number: u8) -> Option<Self> {
        if (number as usize) < SEATS {
            Some(Self(number))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn number(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// All seats from the left of this one, which comes last itself. With the
    /// dealer here it is the order in which the others act; and the first of
    /// them who plays the next hand deals it.
    pub fn leftwards(self) -> impl Iterator<Item = Self> {
        (1..=SEATS as u8).map(move |step| Self((self.0 + step) % SEATS as u8))
    }
}

/// A number the table does not have, in something that was read.
#[cfg(feature = "serde")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoSuchSeat(u8);

#[cfg(feature = "serde")]
impl std::fmt::Display for NoSuchSeat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the table has no seat {}", self.0)
    }
}

#[cfg(feature = "serde")]
impl TryFrom<u8> for Seat {
    type Error = NoSuchSeat;

    fn try_from(number: u8) -> Result<Self, NoSuchSeat> {
        Self::new(number).ok_or(NoSuchSeat(number))
    }
}

#[cfg(feature = "serde")]
impl From<Seat> for u8 {
    fn from(seat: Seat) -> Self {
        seat.number()
    }
}
