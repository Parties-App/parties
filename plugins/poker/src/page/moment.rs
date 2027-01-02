//! The table as the page may say it is at this moment: what the server part
//! said, without how the hand ended while the cards still come.

use parties_plugin::MemberId;
use poker_rules::{Choices, Ending, PotWon, SEATS, Seat, SeatView, Stage, Table};

use super::motion::{End, Look, pots_won, shares};
use crate::talk::{Act, HandState, Player, Sitting, State};

#[derive(Clone, Copy)]
pub struct Moment<'a> {
    pub state: &'a State,
    pub look: &'a Look,
    pub me: MemberId,
    pub now_ms: u64,
    /// What the user pressed and is not answered yet. From then on it is not
    /// their turn any more.
    pub pressed: Option<Act>,
}

impl<'a> Moment<'a> {
    pub fn hand(&self) -> Option<&'a HandState> {
        self.state.hand.as_ref()
    }

    pub fn table(&self) -> Option<&'a Table> {
        self.hand().map(|hand| &hand.seen.table)
    }

    /// Who sits there.
    pub fn sitting(&self, seat: Seat) -> Option<&'a Sitting> {
        self.state.seats.iter().find(|sitting| sitting.seat == seat)
    }

    /// Where the user sits.
    pub fn own(&self) -> Option<&'a Sitting> {
        let mut seats = self.state.seats.iter();
        seats.find(|sitting| sitting.member == self.me)
    }

    /// Whether whoever sits there plays the hand that is shown. When its end is
    /// shown somebody else may have taken the seat.
    pub fn playing(&self, sitting: &Sitting) -> Option<&'a SeatView> {
        let (hand, player) = (self.hand()?, sitting.seat);
        let is_theirs = hand.players.contains(&Player {
            seat: player,
            member: sitting.member,
        });
        let mut seats = hand.seen.table.seats.iter().filter(|_| is_theirs);
        seats.find(|view| view.seat == player)
    }

    /// Who is next, and what they may do, whatever was pressed.
    pub fn next(&self) -> Option<(&'a Choices, MemberId)> {
        match self.table()?.stage {
            Stage::Next(ref choices) => Some((choices, self.hand()?.next()?)),
            Stage::Over(_) => None,
        }
    }

    /// What the user may do, in their turn, until they did it.
    pub fn own_turn(&self) -> Option<&'a Choices> {
        let next = self.next().filter(|_| self.pressed.is_none());
        next.filter(|(_, member)| *member == self.me)
            .map(|(choices, _)| choices)
    }

    /// Whether the time of whoever sits there runs.
    pub fn is_next(&self, sitting: &Sitting) -> bool {
        let next = self.next().is_some_and(|(_, next)| next == sitting.member);
        next && (sitting.member != self.me || self.pressed.is_none())
    }

    /// How the hand ended, once the page says so: a showdown not before its
    /// cards are up, all else at once.
    pub fn ending(&self) -> Option<&'a Ending> {
        match &self.table()?.stage {
            Stage::Over(Ending::Showdown { .. }) if self.look.end < End::Shown => None,
            Stage::Over(ending) => Some(ending),
            Stage::Next(_) => None,
        }
    }

    /// The hand is over, and the page does not say yet how.
    pub fn is_deciding(&self) -> bool {
        let is_over = self
            .table()
            .is_some_and(|table| matches!(table.stage, Stage::Over(_)));
        is_over && self.ending().is_none()
    }

    /// The pots and who won them, the main pot first, once the page says so.
    pub fn won(&self) -> &'a [PotWon] {
        self.ending().map_or(&[], pots_won)
    }

    /// What goes to who sits there, when it is theirs.
    pub fn won_by(&self, sitting: &Sitting) -> Option<u64> {
        self.playing(sitting)?;
        let won = shares(self.won()).into_iter();
        let mut won = won.filter(|(seat, _)| *seat == sitting.seat);
        won.next().map(|(_, chips)| chips)
    }

    /// The chips of who sits there, without what is still to come to them.
    pub fn chips(&self, sitting: &Sitting) -> u64 {
        let Some(Stage::Over(ending)) = self.table().map(|table| &table.stage) else {
            return sitting.chips;
        };
        if self.look.end == End::Paid || self.playing(sitting).is_none() {
            return sitting.chips;
        }
        let to_come = shares(pots_won(ending)).into_iter();
        let to_come = to_come.filter(|(seat, _)| *seat == sitting.seat);
        let to_come: u64 = to_come.map(|(_, chips)| chips).sum();
        sitting.chips.saturating_sub(to_come)
    }

    /// Whether whoever sits there is still in with nothing left to bet. Until the
    /// end of the hand is told, that is who has nothing.
    pub fn is_all_in(&self, sitting: &Sitting) -> bool {
        let Some(view) = self.playing(sitting) else {
            return false;
        };
        let decides = !matches!(self.look.end, End::Open | End::Paid);
        view.all_in || (decides && !view.folded && self.chips(sitting) == 0)
    }

    /// The seats that are drawn, clockwise from the lower side: all that are
    /// taken, and of those that are free the first until there are `most`.
    pub fn seats(&self, most: usize, has_free: bool) -> Vec<Seat> {
        let taken = self.state.seats.len();
        let mut free = if has_free {
            most.saturating_sub(taken)
        } else {
            0
        };
        let all = (0..SEATS as u8).filter_map(Seat::new);
        let shown = all.filter(|seat| {
            let is_taken = self.sitting(*seat).is_some();
            let is_shown = is_taken || free > 0;
            free -= usize::from(is_shown && !is_taken);
            is_shown
        });
        let mut shown: Vec<_> = shown.collect();
        let own = self.own().map(|own| own.seat);
        let first = shown.iter().position(|seat| Some(*seat) == own);
        shown.rotate_left(first.unwrap_or(0));
        shown
    }
}
