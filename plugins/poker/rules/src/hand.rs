//! A hand from the blinds to the showdown.

mod choices;
mod ending;

pub use choices::{ActError, Action, Choices, Raise};

use std::error::Error;
use std::fmt;

use crate::card::Card;
use crate::event::{Event, Happened, Why};
use crate::pots::{self, Pot, Stake};
use crate::seat::Seat;
use crate::setup::{Setup, SetupError};
use crate::shuffle::Deck;
use crate::view::Ending;

/// The parts of a hand between which cards come on the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Street {
    BeforeFlop,
    Flop,
    Turn,
    River,
}

impl Street {
    fn next(self) -> Option<Self> {
        match self {
            Self::BeforeFlop => Some(Self::Flop),
            Self::Flop => Some(Self::Turn),
            Self::Turn => Some(Self::River),
            Self::River => None,
        }
    }

    /// How many cards are on the table.
    const fn cards(self) -> usize {
        match self {
            Self::BeforeFlop => 0,
            Self::Flop => 3,
            Self::Turn => 4,
            Self::River => 5,
        }
    }
}

/// One hand. Secret: it knows all cards that are dealt and those to come.
/// [`Hand::seen_by`] says what of it somebody may know.
///
/// It ends after at most as many actions as there are players, for each of the
/// four streets and for each raise. How many raises there can be is a matter of
/// the chips alone: each but an all-in is at least the big blind.
#[derive(Clone, PartialEq, Eq)]
pub struct Hand {
    /// From the left of the dealer, who is the last of them: the order in which
    /// they are dealt to, act, and get odd chips.
    pub(crate) players: Vec<Player>,
    pub(crate) small_blind: u64,
    pub(crate) big_blind: u64,
    /// All five; [`Hand::board_open`] are those on the table.
    board: [Card; 5],
    pub(crate) street: Street,
    /// What has to be called even if less lies there: the big blind before the
    /// flop, whoever posts less of it, and nothing later.
    entry: u64,
    /// The last full raise of this street, by which the next has to raise.
    full_raise: u64,
    pub(crate) stage: Stage,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Player {
    pub seat: Seat,
    pub cards: [Card; 2],
    came_with: u64,
    pub stack: u64,
    /// What lies in front of the seat.
    pub bet: u64,
    /// What went into the pots before.
    in_pots: u64,
    pub folded: bool,
    /// Has done something on this street; posting a blind is none.
    acted: bool,
}

impl Player {
    fn can_bet(&self) -> bool {
        !self.folded && self.stack > 0
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Stage {
    /// The place in `players` of who is next.
    Next(usize),
    Over(Ending),
}

/// The hand is over and can no longer be given up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandOver;

impl fmt::Display for HandOver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the hand is over")
    }
}

impl Error for HandOver {}

impl Hand {
    /// Posts the blinds, deals, and says who is next.
    ///
    /// The cards are dealt one at a time from the left of the dealer, twice
    /// around, and those after them are for the table. Between two players the
    /// dealer posts the small blind, and so acts first before the flop and last
    /// after it.
    pub fn start(setup: &Setup, deck: &Deck) -> Result<(Self, Happened), SetupError> {
        let seated = setup.players()?;
        let count = seated.len();
        let cards = deck.cards();
        let player = |(place, (seat, stack))| Player {
            seat,
            cards: [cards[place], cards[count + place]],
            came_with: stack,
            stack,
            bet: 0,
            in_pots: 0,
            folded: false,
            acted: false,
        };
        let small = if count == 2 { 1 } else { 0 };
        let big = (small + 1) % count;
        let mut hand = Self {
            players: seated.into_iter().enumerate().map(player).collect(),
            small_blind: setup.small_blind,
            big_blind: setup.big_blind,
            // At most 9 players have two cards each.
            board: std::array::from_fn(|place| cards[2 * count + place]),
            street: Street::BeforeFlop,
            entry: setup.big_blind,
            full_raise: setup.big_blind,
            stage: Stage::Next(small),
        };

        let mut happened = Happened::nothing();
        hand.bet(small, setup.small_blind, Why::SmallBlind, &mut happened);
        hand.bet(big, setup.big_blind, Why::BigBlind, &mut happened);
        for round in 0..2 {
            for player in &hand.players {
                happened.push_dealt(player.seat, player.cards[round]);
            }
        }
        hand.go_on(big, &mut happened);
        Ok((hand, happened))
    }

    /// Lets `seat` do something. What is not allowed changes nothing.
    pub fn act(&mut self, seat: Seat, action: Action) -> Result<Happened, ActError> {
        let Stage::Next(next) = self.stage else {
            return Err(ActError::HandOver);
        };
        let choices = self.choices_of(next);
        choices.check(seat, action)?;

        let mut happened = Happened::nothing();
        match action {
            Action::Fold => {
                self.players[next].folded = true;
                happened.push(Event::Folded(seat));
            }
            Action::Check => happened.push(Event::Checked(seat)),
            Action::Call => self.bet(next, choices.call, Why::Call, &mut happened),
            Action::RaiseTo(to) => {
                self.full_raise = self.full_raise.max(to - self.to_match(next));
                let chips = to - self.players[next].bet;
                self.bet(next, chips, Why::Raise, &mut happened);
            }
        }
        self.players[next].acted = true;
        self.go_on(next, &mut happened);
        Ok(happened)
    }

    /// Gives the hand up: everybody has the chips they came with. A hand that is
    /// over stays as it ended.
    pub fn break_off(&mut self) -> Result<Happened, HandOver> {
        if self.is_over() {
            return Err(HandOver);
        }
        for player in &mut self.players {
            player.stack = player.came_with;
            player.bet = 0;
            player.in_pots = 0;
        }
        self.stage = Stage::Over(Ending::BrokenOff);
        let mut happened = Happened::nothing();
        happened.push(Event::BrokenOff);
        Ok(happened)
    }

    #[must_use]
    pub fn is_over(&self) -> bool {
        matches!(self.stage, Stage::Over(_))
    }

    /// Who is next and what they may do; `None` when the hand is over.
    #[must_use]
    pub fn choices(&self) -> Option<Choices> {
        match self.stage {
            Stage::Next(next) => Some(self.choices_of(next)),
            Stage::Over(_) => None,
        }
    }

    /// The chips of each player behind the bets: when the hand is over, what
    /// they leave it with.
    pub fn stacks(&self) -> impl Iterator<Item = (Seat, u64)> {
        self.players
            .iter()
            .map(|player| (player.seat, player.stack))
    }

    pub(crate) fn dealer(&self) -> Seat {
        self.players[self.players.len() - 1].seat
    }

    pub(crate) fn board_open(&self) -> &[Card] {
        &self.board[..self.street.cards()]
    }

    pub(crate) fn pots(&self) -> Vec<Pot> {
        let stake = |player: &Player| Stake {
            seat: player.seat,
            chips: player.in_pots,
            folded: player.folded,
        };
        pots::pots(&self.players.iter().map(stake).collect::<Vec<_>>())
    }

    /// Puts chips in front of a seat, or all it has.
    fn bet(&mut self, place: usize, chips: u64, why: Why, happened: &mut Happened) {
        let player = &mut self.players[place];
        let chips = chips.min(player.stack);
        player.stack -= chips;
        player.bet += chips;
        happened.push(Event::Bet {
            seat: player.seat,
            why,
            chips,
            bet: player.bet,
            all_in: player.stack == 0,
        });
    }

    /// Asks the next after `last`, or deals and asks, or ends the hand.
    fn go_on(&mut self, mut last: usize, happened: &mut Happened) {
        loop {
            let contested = self.players.iter().filter(|player| !player.folded).count() > 1;
            if contested && let Some(next) = self.next_after(last) {
                self.stage = Stage::Next(next);
                happened.push(Event::Next(self.choices_of(next)));
                return;
            }
            self.collect(happened);
            let Some(street) = self.street.next().filter(|_| contested) else {
                self.finish(happened);
                return;
            };
            self.open(street, happened);
            last = self.players.len() - 1;
        }
    }

    /// Who has to answer, from the left of `last`.
    fn next_after(&self, last: usize) -> Option<usize> {
        let count = self.players.len();
        (1..=count).map(|step| (last + step) % count).find(|place| {
            let player = &self.players[*place];
            let owes = player.bet < self.to_match(*place);
            player.can_bet() && (owes || (!player.acted && self.others_can_bet(*place)))
        })
    }

    /// Ends the betting of a street: what nobody called goes back, the rest into
    /// the pots.
    fn collect(&mut self, happened: &mut Happened) {
        let mut bets: Vec<_> = self.players.iter().map(|player| player.bet).collect();
        bets.sort_unstable();
        // At least two play.
        let second = bets[bets.len() - 2];
        for player in &mut self.players {
            if player.bet > second {
                let chips = player.bet - second;
                player.bet -= chips;
                player.stack += chips;
                happened.push(Event::UncalledBack {
                    seat: player.seat,
                    chips,
                });
            }
        }
        if second == 0 {
            return;
        }
        for player in &mut self.players {
            player.in_pots += player.bet;
            player.bet = 0;
        }
        happened.push(Event::Collected { pots: self.pots() });
    }

    fn open(&mut self, street: Street, happened: &mut Happened) {
        let before = self.street.cards();
        self.street = street;
        self.entry = 0;
        self.full_raise = self.big_blind;
        for player in &mut self.players {
            player.acted = false;
        }
        let cards = self.board_open()[before..].to_vec();
        happened.push(Event::OnTheTable { street, cards });
    }

    fn highest_bet(&self) -> u64 {
        self.players
            .iter()
            .map(|player| player.bet)
            .max()
            .unwrap_or(0)
    }

    fn others_can_bet(&self, place: usize) -> bool {
        self.players
            .iter()
            .enumerate()
            .any(|(other, player)| other != place && player.can_bet())
    }

    /// What has to lie in front of this player for a call.
    fn to_match(&self, place: usize) -> u64 {
        // Against all-in players alone the rest of a blind that one of them
        // could not post would only come back.
        let entry = if self.others_can_bet(place) {
            self.entry
        } else {
            0
        };
        self.highest_bet().max(entry)
    }
}
