//! What somebody may see of a hand.

use std::fmt;

use crate::best::{Best, Called};
use crate::card::Card;
use crate::event::{Event, Happened, PotWon, Shown};
use crate::hand::{self, Choices, Hand, Player, Street};
use crate::pots::Pot;
use crate::seat::Seat;

/// Who looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Viewer {
    /// Who sits there, and sees their own cards. A seat that does not play
    /// this hand sees what a watcher sees.
    Seat(Seat),
    Watcher,
}

impl Viewer {
    pub(crate) fn is(self, seat: Seat) -> bool {
        self == Self::Seat(seat)
    }
}

/// All that one [`Viewer`] may know: made to be sent to them.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Seen {
    /// Whose view it is. That of a seat is for nobody else.
    pub viewer: Viewer,
    /// How the hand stands, after the events.
    pub table: Table,
    /// What happened, in order.
    pub events: Vec<Event>,
}

/// How a hand stands, for one [`Viewer`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Table {
    pub dealer: Seat,
    pub small_blind: u64,
    pub big_blind: u64,
    pub street: Street,
    /// The cards on the table: none, three, four or five.
    pub board: Vec<Card>,
    /// Without the bets in front of the seats. None once they are won.
    pub pots: Vec<Pot>,
    /// Who plays this hand, by the number of the seat.
    pub seats: Vec<SeatView>,
    /// The cards of who looks. `None` for who does not play this hand.
    pub own: Option<Own>,
    pub stage: Stage,
}

/// A seat as everybody sees it. What its cards are is told at the showdown:
/// [`Ending::Showdown`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SeatView {
    pub seat: Seat,
    /// The chips behind the bet.
    pub stack: u64,
    /// The chips in front of the seat.
    pub bet: u64,
    pub folded: bool,
    /// Still in, with no chips left to bet. Not any more when the hand is over.
    pub all_in: bool,
}

/// The cards of who looks.
#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Own {
    pub cards: [Card; 2],
    /// What they make with the cards on the table so far.
    pub called: Called,
    /// The five that count, from the flop on.
    pub best: Option<Best>,
}

/// Whether the hand goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Stage {
    /// Somebody is next, and may do this.
    Next(Choices),
    Over(Ending),
}

/// How a hand ended.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Ending {
    /// All but one folded. Nobody shows anything.
    Uncontested { won: PotWon },
    /// Who was still in shows, from the left of the dealer.
    Showdown {
        shown: Vec<Shown>,
        /// The main pot first.
        won: Vec<PotWon>,
    },
    /// Given up: everybody has the chips they came with.
    BrokenOff,
}

/// Not the cards, nor what they make: they are for one seat and for no log.
impl fmt::Debug for Own {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Own").finish_non_exhaustive()
    }
}

/// As a watcher sees it.
impl fmt::Debug for Hand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Hand")
            .field(&self.table(Viewer::Watcher))
            .finish()
    }
}

impl Hand {
    /// What `viewer` may know of the hand as it stands and of what `happened`
    /// in it: the one way to anything that is sent. For who comes later,
    /// [`Happened::nothing`].
    ///
    /// The cards of others are in it only as what they showed at the showdown,
    /// those of who folded never, and neither are the cards to come.
    #[must_use]
    pub fn seen_by(&self, happened: &Happened, viewer: Viewer) -> Seen {
        Seen {
            viewer,
            table: self.table(viewer),
            events: happened.seen_by(viewer),
        }
    }

    fn table(&self, viewer: Viewer) -> Table {
        let over = matches!(self.stage, hand::Stage::Over(_));
        let mut seats: Vec<_> = self
            .players
            .iter()
            .map(|player| player.view(over))
            .collect();
        seats.sort_unstable_by_key(|seat| seat.seat);
        let own = self.players.iter().find(|player| viewer.is(player.seat));
        Table {
            dealer: self.dealer(),
            small_blind: self.small_blind,
            big_blind: self.big_blind,
            street: self.street,
            board: self.board_open().to_vec(),
            pots: if over { Vec::new() } else { self.pots() },
            seats,
            own: own.map(|player| Own::new(player.cards, self.board_open())),
            stage: match &self.stage {
                hand::Stage::Next(next) => Stage::Next(self.choices_of(*next)),
                hand::Stage::Over(ending) => Stage::Over(ending.clone()),
            },
        }
    }
}

impl Player {
    fn view(&self, over: bool) -> SeatView {
        SeatView {
            seat: self.seat,
            stack: self.stack,
            bet: self.bet,
            folded: self.folded,
            all_in: !over && self.stack == 0,
        }
    }
}

impl Own {
    fn new(cards: [Card; 2], board: &[Card]) -> Self {
        let best = Best::of(&[&cards, board].concat());
        let called = best.map_or_else(|| Called::of_two(cards), |best| best.called);
        Self {
            cards,
            called,
            best,
        }
    }
}
