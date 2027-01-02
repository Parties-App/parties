//! What happened in a hand, as a film: one [`Look`] of the table after the
//! other, each for as long as its motion takes.
//!
//! The last one is not made of what happened. It is what the state says
//! ([`Film::shows`]), so whatever was missed, cut or not understood, in the end
//! everything lies where it belongs. What moves between two looks goes by its
//! number: a pile of chips keeps it from the seat to the pot.

use std::collections::VecDeque;

use poker_rules::{Ending, Event, PotWon, Seat, Stage, Table, Why};

use super::sounds::{Note, Notes};
use crate::talk::{HandState, State};

/// A card on its way from the deck to a seat.
pub const DEAL_MS: u16 = 220;
/// From one card to the next.
pub const DEAL_EACH_MS: u16 = 70;
/// A card on its way to the table.
pub const BOARD_MS: u16 = 260;
pub const BET_MS: u16 = 200;
pub const GATHER_MS: u16 = 260;
/// A card that rises or falls at the showdown.
pub const LIFT_MS: u16 = 260;
/// From one of the five that count to the next.
pub const LIFT_EACH_MS: u16 = 60;
/// What won lies there for so long before the pot goes to them.
const SHOWN_MS: u16 = 600;
pub const PAY_MS: u16 = 320;
/// When nobody can bet any more, one street comes after the other so that
/// everybody can look. The server part leaves as much time for it.
const STREET_MS: u16 = 1_000;
/// So many cards lie on the table after the flop, the turn and the river.
const STREETS: [usize; 3] = [3, 4, 5];
/// What happened is not shown for longer than this when somebody is next.
const MOST_BEFORE_A_TURN_MS: u64 = 1_900;
/// The result is to be read for so long at least.
const READ_MS: u64 = 1_500;

/// Where a pile of chips can lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// On the plate of a seat: it is not drawn there, but goes there and comes
    /// from there.
    Plate(Seat),
    /// In front of a seat.
    Bet(Seat),
    Pot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pile {
    /// No other pile of this page has it.
    pub number: u32,
    pub chips: u64,
    pub at: Spot,
    /// It sets off there. None for what lies or goes on from where it was.
    pub from: Option<Spot>,
    /// How long it takes. 0 for what lies.
    pub ms: u16,
}

/// How far the end of a hand is told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum End {
    /// It goes on.
    #[default]
    Open,
    /// It is over, and the page does not say so yet: cards still come.
    Decides,
    /// The cards are up, and those that count are lifted.
    Shown,
    /// The pot goes to who won it.
    Pays,
    /// Everybody has what they won.
    Paid,
}

/// What lies on the table at one moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub hand: u64,
    /// So many cards lie on the table.
    pub board: usize,
    /// The last so many of them come just now.
    pub fresh: usize,
    /// Who is dealt a card just now, in this order, each of them twice.
    pub dealt: Vec<Seat>,
    /// But for that of the pot, which is there whenever something is in it.
    pub piles: Vec<Pile>,
    pub pot: u64,
    pub end: End,
}

/// What may be one look: several of a kind that follow each other are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut {
    Deal,
    Bet,
    Back,
    Gather,
    Street,
    Shown,
    Pays,
}

struct Frame {
    look: Look,
    /// How long it is to be seen.
    ms: u64,
}

#[derive(Default)]
pub struct Film {
    /// Those to come, the one that is shown in front, each with its end.
    frames: VecDeque<(u64, Look)>,
    rest: Look,
    /// What is heard with those to come.
    notes: Notes,
    /// Piles of this page so far.
    piles: u32,
}

impl Film {
    pub fn look(&self) -> &Look {
        self.frames.front().map_or(&self.rest, |(_, look)| look)
    }

    pub fn is_at_rest(&self) -> bool {
        self.frames.is_empty()
    }

    /// When it goes on.
    pub fn next(&self) -> Option<u64> {
        self.frames.front().map(|(end, _)| *end)
    }

    /// When there is something to hear.
    pub fn next_note(&self) -> Option<u64> {
        self.notes.next()
    }

    /// What is to be heard by now.
    pub fn take_notes(&mut self, now_ms: u64) -> Vec<Note> {
        self.notes.take(now_ms)
    }

    /// When everything is where it belongs.
    #[cfg(test)]
    pub fn ends_at(&self) -> Option<u64> {
        self.frames.back().map(|(end, _)| *end)
    }

    /// Time passed.
    pub fn goes_on(&mut self, now_ms: u64) {
        while self.next().is_some_and(|end| end <= now_ms) {
            self.frames.pop_front();
        }
    }

    /// Everything is where it belongs, at once.
    pub fn rests(&mut self, now_ms: u64) {
        self.frames.clear();
        self.notes.all_now(now_ms);
    }

    /// The server part said this. `is_still` is for who wants nothing to move.
    pub fn shows(&mut self, state: &State, now_ms: u64, is_still: bool) {
        let hand = state.turn.hand;
        let Some(now) = &state.hand else {
            self.frames.clear();
            self.notes.clear();
            self.rest = Look {
                hand,
                ..Look::default()
            };
            return;
        };
        let had = std::mem::take(&mut self.rest);
        let is_known = had.hand == hand;
        let had = if is_known {
            had
        } else {
            self.frames.clear();
            self.notes.clear();
            Look {
                hand,
                ..Look::default()
            }
        };
        let is_news = !now.seen.events.is_empty();
        // A page that is opened while the end is shown, perhaps long after.
        let has_won = match &now.seen.table.stage {
            Stage::Over(ending) => !pots_won(ending).is_empty(),
            Stage::Next(_) => false,
        };
        let joins = !is_known && !is_news && has_won;
        let mut reel = Reel::new(had.clone(), &mut self.piles);
        if joins && !is_still {
            reel.joins(now);
        } else if is_news {
            reel.takes(now);
        }
        let mut frames = reel.frames;
        if is_still {
            self.rests(now_ms);
            for frame in frames.drain(..) {
                self.notes.of(&frame.look, now_ms, now_ms);
            }
            self.notes.all_now(now_ms);
        }
        let last = frames.last().map_or(&had, |frame| &frame.look);
        self.rest = at_rest(&now.seen.table, last, &mut self.piles);
        if (is_news || joins) && !is_still {
            let began_ms = if joins { now.time.start_ms } else { now_ms };
            self.plays(frames, (began_ms, now_ms), most_ms(now, began_ms));
            self.goes_on(now_ms);
        }
    }

    /// One after the other from then on, the newest of them if it is too much.
    fn plays(&mut self, frames: Vec<Frame>, (began_ms, now_ms): (u64, u64), most_ms: u64) {
        let mut left: u64 = frames.iter().map(|frame| frame.ms).sum();
        let mut end = began_ms;
        self.frames.clear();
        self.notes.clear();
        for frame in frames {
            let is_too_much = left > most_ms;
            left -= frame.ms;
            if !is_too_much {
                self.notes.of(&frame.look, end, now_ms);
                end += frame.ms;
                self.frames.push_back((end, frame.look));
            }
        }
    }
}

/// How long what happened may be shown, from then on.
fn most_ms(hand: &HandState, began_ms: u64) -> u64 {
    match hand.seen.table.stage {
        Stage::Next(_) => MOST_BEFORE_A_TURN_MS,
        Stage::Over(_) => hand.time.end_ms.saturating_sub(began_ms + READ_MS),
    }
}

/// Where everything lies when nothing moves: by the state alone. Of `had` it
/// has the numbers of the piles that lie there still.
fn at_rest(table: &Table, had: &Look, piles: &mut u32) -> Look {
    let is_over = matches!(table.stage, Stage::Over(_));
    let bets = table.seats.iter().filter(|seat| seat.bet > 0);
    let bets = bets.map(|seat| {
        let at = Spot::Bet(seat.seat);
        let lies = had.piles.iter().rev().find(|pile| pile.at == at);
        let number = lies.map_or_else(|| next(piles), |pile| pile.number);
        Pile::lying(number, seat.bet, at)
    });
    Look {
        hand: had.hand,
        board: table.board.len(),
        fresh: 0,
        dealt: Vec::new(),
        piles: bets.collect(),
        pot: table.pots.iter().map(|pot| pot.chips).sum(),
        end: if is_over { End::Paid } else { End::Open },
    }
}

fn next(piles: &mut u32) -> u32 {
    *piles = piles.wrapping_add(1);
    *piles
}

impl Pile {
    const fn lying(number: u32, chips: u64, at: Spot) -> Self {
        Self {
            number,
            chips,
            at,
            from: None,
            ms: 0,
        }
    }
}

impl Look {
    /// What was on its way is there. What lies under something else, went to a
    /// plate or into the pot is gone.
    fn lands(&mut self) {
        self.fresh = 0;
        self.dealt.clear();
        let all = std::mem::take(&mut self.piles);
        let is_last = |pile: &Pile| {
            let of_seat = all.iter().filter(|other| other.at == pile.at);
            of_seat.map(|other| other.number).max() == Some(pile.number)
        };
        let lies = |pile: &&Pile| matches!(pile.at, Spot::Bet(_)) && is_last(pile);
        let lying = all.iter().filter(lies);
        self.piles = lying
            .map(|pile| Pile::lying(pile.number, pile.chips, pile.at))
            .collect();
    }
}

/// Cuts what happened into looks.
struct Reel<'a> {
    frames: Vec<Frame>,
    /// How it is after the last of them.
    look: Look,
    cut: Option<Cut>,
    piles: &'a mut u32,
}

impl<'a> Reel<'a> {
    fn new(look: Look, piles: &'a mut u32) -> Self {
        Self {
            frames: Vec::new(),
            look,
            cut: None,
            piles,
        }
    }

    /// Changes the look that is open, or begins a new one.
    fn cut(&mut self, cut: Cut, ms: u16, change: impl FnOnce(&mut Look, &mut u32)) {
        let goes_on = self.cut == Some(cut) && cut != Cut::Street;
        if goes_on {
            self.frames.pop();
        } else {
            self.look.lands();
        }
        change(&mut self.look, self.piles);
        self.cut = Some(cut);
        self.frames.push(Frame {
            look: self.look.clone(),
            ms: ms.into(),
        });
    }

    fn takes(&mut self, hand: &HandState) {
        let is_over = matches!(hand.seen.table.stage, Stage::Over(_));
        if is_over {
            self.look.end = End::Decides;
        }
        for event in &hand.seen.events {
            self.takes_one(event, is_over);
        }
        if let Stage::Over(ending) = &hand.seen.table.stage {
            self.ends(ending);
        }
    }

    /// The hand ended, and this page was opened since. It is not told what
    /// happened, and shows from the state alone what the others see: not before
    /// them, for what else lay on the table went into the pot first.
    fn joins(&mut self, hand: &HandState) {
        let Stage::Over(ending) = &hand.seen.table.stage else {
            return;
        };
        let all = hand.seen.table.board.len();
        let first = all.saturating_sub(hand.run_out.into());
        self.look.board = first;
        self.look.pot = pots_won(ending).iter().map(|won| won.chips).sum();
        self.look.end = End::Decides;
        self.cut(Cut::Gather, BET_MS + GATHER_MS, |_, _| {});
        for board in STREETS
            .into_iter()
            .filter(|cards| (first + 1..=all).contains(cards))
        {
            self.cut(Cut::Street, STREET_MS, |look, _| {
                look.fresh = board - look.board;
                look.board = board;
            });
        }
        self.ends(ending);
    }

    fn takes_one(&mut self, event: &Event, is_over: bool) {
        match event {
            Event::Bet { seat, why, bet, .. } => {
                let cut = match why {
                    Why::SmallBlind | Why::BigBlind => Cut::Deal,
                    Why::Call | Why::Raise => Cut::Bet,
                };
                self.cut(cut, BET_MS, |look, piles| {
                    look.goes(
                        next(piles),
                        *bet,
                        Spot::Plate(*seat),
                        Spot::Bet(*seat),
                        BET_MS,
                    );
                });
            }
            Event::Dealt(dealt) => {
                let before = u16::try_from(self.look.dealt.len()).unwrap_or(0);
                let ms = before.saturating_mul(DEAL_EACH_MS).saturating_add(DEAL_MS);
                self.cut(Cut::Deal, ms, |look, _| look.dealt.push(dealt.seat));
            }
            Event::UncalledBack { seat, chips } => self.cut(Cut::Back, BET_MS, |look, piles| {
                look.takes_back(*seat, *chips, next(piles));
            }),
            Event::Collected { pots } => {
                self.cut(Cut::Gather, GATHER_MS, |look, _| look.gathers());
                // The number changes when the chips are there.
                self.look.pot = pots.iter().map(|pot| pot.chips).sum();
            }
            Event::OnTheTable { cards, .. } => {
                let ms = match u16::try_from(cards.len()) {
                    Ok(count @ 1..=5) if !is_over => BOARD_MS + (count - 1) * DEAL_EACH_MS,
                    _ => STREET_MS,
                };
                self.cut(Cut::Street, ms, |look, _| {
                    look.board += cards.len();
                    look.fresh = cards.len();
                });
            }
            Event::Next(_)
            | Event::Checked(_)
            | Event::Folded(_)
            | Event::Shown(_)
            | Event::Won(_)
            | Event::BrokenOff => {}
        }
    }

    fn ends(&mut self, ending: &Ending) {
        let won = pots_won(ending);
        if won.is_empty() {
            return;
        }
        self.cut(Cut::Shown, SHOWN_MS, |look, _| {
            look.pot = won.iter().map(|won| won.chips).sum();
            look.end = End::Shown;
        });
        self.cut(Cut::Pays, PAY_MS, |look, piles| {
            look.pot = 0;
            look.end = End::Pays;
            for (seat, chips) in shares(won) {
                look.goes(next(piles), chips, Spot::Pot, Spot::Plate(seat), PAY_MS);
            }
        });
    }
}

/// The pots and who won them, the main pot first.
pub fn pots_won(ending: &Ending) -> &[PotWon] {
    match ending {
        Ending::Uncontested { won } => std::slice::from_ref(won),
        Ending::Showdown { won, .. } => won,
        Ending::BrokenOff => &[],
    }
}

/// How much each winner gets of all pots together.
pub fn shares(won: &[PotWon]) -> Vec<(Seat, u64)> {
    let mut all: Vec<(Seat, u64)> = Vec::new();
    for share in won.iter().flat_map(|won| &won.shares) {
        match all.iter_mut().find(|(seat, _)| *seat == share.seat) {
            Some((_, chips)) => *chips += share.chips,
            None => all.push((share.seat, share.chips)),
        }
    }
    all
}

impl Look {
    fn goes(&mut self, number: u32, chips: u64, from: Spot, at: Spot, ms: u16) {
        self.piles.push(Pile {
            number,
            chips,
            at,
            from: Some(from),
            ms,
        });
    }

    fn gathers(&mut self) {
        for pile in &mut self.piles {
            pile.at = Spot::Pot;
            pile.ms = GATHER_MS;
        }
    }

    /// What nobody called goes back: all of a pile, or a part of it.
    fn takes_back(&mut self, seat: Seat, chips: u64, number: u32) {
        let at = Spot::Bet(seat);
        let Some(pile) = self.piles.iter_mut().find(|pile| pile.at == at) else {
            return;
        };
        if pile.chips <= chips {
            pile.at = Spot::Plate(seat);
            pile.ms = BET_MS;
        } else {
            pile.chips -= chips;
            self.goes(number, chips, at, Spot::Plate(seat), BET_MS);
        }
    }
}
