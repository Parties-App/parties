//! What the parts say to each other.
//!
//! The server part says one thing only: a [`State`], which is all there is to
//! show to one page, and what happened since the last one. A page needs to
//! remember nothing but the last of them.
//!
//! The cards in it come from [`Hand::seen_by`](poker_rules::Hand::seen_by) and
//! from nowhere else.

use parties_plugin::text::{Message, Timed, message};
use parties_plugin::{MemberId, Talk};
use poker_rules::{Action, Seat, Seen};
use serde::{Deserialize, Serialize};

/// The most watchers a state names.
pub const MAX_WATCHERS_NAMED: usize = 50;

pub struct PokerTalk;

impl Talk for PokerTalk {
    type FromPage = Press;
    type FromServer = State;
}

/// What a page saw when something was pressed on it. A state says it, and the
/// page sends it back as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    /// The hand that runs, or else the last one. No two hands of an activity
    /// have the same, and those of a run before have others.
    pub hand: u64,
    /// How often somebody acted in it.
    pub number: u32,
}

/// Somebody pressed something. It is the word of a stranger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Press {
    pub seen: Turn,
    /// How many chips the page said one gets ([`Terms::stack`]). What brings
    /// chips is done for no other number.
    pub stack: u64,
    pub act: Act,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Act {
    /// Takes a free seat, with the chips one left the table with, or else with
    /// new ones.
    SitDown(Seat),
    Leave,
    /// New chips for who has none left.
    BuyIn,
    /// When the game is over: new chips for everybody who sits.
    PlayAgain,
    /// In one's turn.
    Play(Action),
    /// Somebody who is away is here.
    Back,
}

/// All that one page shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub turn: Turn,
    /// Who sits, by the number of the seat. The other seats are free.
    pub seats: Vec<Sitting>,
    /// The hand that runs, or the last one for as long as its end is shown.
    pub hand: Option<HandState>,
    pub next: Next,
    pub terms: Terms,
    pub session: SessionState,
    pub watchers: Watchers,
    pub you: You,
}

/// Somebody at the table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sitting {
    pub seat: Seat,
    pub member: MemberId,
    /// Without the bet in front of them.
    pub chips: u64,
    /// None for who is there.
    pub away: Option<Away>,
    /// For whoever has no chips: how long the seat is kept for them. It stands
    /// still while nobody can play and a seat is free.
    pub out: Option<Timed>,
    /// Gets up when the hand lets them.
    pub leaves: bool,
}

/// Somebody is dealt no new hand until they open a page or press something.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Away {
    /// How long the seat is kept for them.
    pub kept: Timed,
    /// They have a page open, and let their turns pass. Who has none lost the
    /// connection or closed it.
    pub has_page: bool,
}

/// A hand, as the member of the page may see it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HandState {
    /// How it stands, and what happened in it since the last state, in order.
    /// Nothing happened for a page that was opened just now.
    pub seen: Seen,
    /// Who plays it. By the time its end is shown somebody else may sit there.
    pub players: Vec<Player>,
    /// The time whoever is next has; of a hand that is over, for how long its
    /// end is shown.
    pub time: Timed,
    /// So many cards came on the table with the end of the hand, because nobody
    /// could bet any more. They are shown one after the other, and until then
    /// nobody is to read who won, on a page that was opened meanwhile as little
    /// as on the others.
    pub run_out: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub seat: Seat,
    pub member: MemberId,
}

/// What the table waits for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Next {
    /// For two who have chips and are not away.
    Players,
    /// The next hand starts.
    Hand(Timed),
    /// Whoever is next in the hand.
    Turn,
    /// Of those who sit all but one have lost everything, and nobody buys in a
    /// second time. Somebody who sits presses "Play again", or somebody with
    /// chips sits down.
    Game,
}

/// For what one plays. It counts for whoever buys in from now on: those who
/// did before may have got another number of chips ([`Balance::bought_in`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Terms {
    /// What a buy-in brings.
    pub stack: u64,
    pub buy_in_again: bool,
    /// Of the hand that runs, and between two hands of the next one.
    pub blinds: Blinds,
    /// None when they do not grow, or not any more.
    pub growth: Option<Growth>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blinds {
    pub small: u64,
    pub big: u64,
}

/// The first hand that is dealt after this time has these blinds: one that runs
/// longer than that keeps its own. The time stands still while nobody can play.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Growth {
    pub to: Blinds,
    pub time: Timed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionState {
    /// A moment of the party.
    pub since_ms: u64,
    /// How many hands were played to their end.
    pub hands: u32,
    /// Everybody who ever sat down, in the order they came.
    pub people: Vec<Balance>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Balance {
    pub member: MemberId,
    /// Won or lost, without the hand that runs. All of them make 0.
    pub chips: i64,
    /// How often they bought in.
    pub buy_ins: u32,
    /// How many chips they got for it, all together.
    pub bought_in: u64,
}

/// Who has the page open and does not sit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watchers {
    /// The first [`MAX_WATCHERS_NAMED`] of them.
    pub members: Vec<MemberId>,
    pub count: u32,
}

/// What the member of the page may press beside what is theirs in a turn,
/// which the hand says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct You {
    /// On any free seat.
    pub sit_down: bool,
    pub buy_in: bool,
    pub play_again: bool,
}

/// The line under the channel: how many sit, who is next in a hand, and what
/// the table waits for.
pub fn line(sitting: usize, turn: Option<MemberId>, next: &Next) -> Message {
    match (sitting, turn, next) {
        (0, ..) => message("line-empty"),
        (_, Some(turn), _) => message("line-to-play")
            .number("players", sitting)
            .member("next", turn),
        (_, None, Next::Hand(_)) => message("line-between").number("players", sitting),
        (_, None, _) => message("line-waiting"),
    }
}

impl HandState {
    /// Who is next.
    pub fn next(&self) -> Option<MemberId> {
        let poker_rules::Stage::Next(choices) = &self.seen.table.stage else {
            return None;
        };
        let player = self
            .players
            .iter()
            .find(|player| player.seat == choices.seat);
        player.map(|player| player.member)
    }
}
