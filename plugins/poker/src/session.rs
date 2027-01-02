//! Who has won and lost what since the activity began, and who sits where:
//! all that is kept in a file.
//!
//! Nothing here knows of a hand that runs: until it is over, everybody has the
//! chips from before it. So a server that stops in the middle of one gives
//! every bet back by itself, and no file can hold a card.

use std::collections::BTreeSet;

use parties_plugin::MemberId;
use poker_rules::{MOST_CHIPS, SEATS, Seat};
use serde::{Deserialize, Serialize};

use crate::settings::LAST_LEVEL;

/// The most people one session counts. Who comes after them watches.
pub const MAX_PEOPLE: usize = 256;

/// The seat to the left of which the first seat is: its neighbour deals first.
const LAST_SEAT: Seat = Seat::new(SEATS as u8 - 1).expect("a table has this seat");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub since_ms: u64,
    /// How many hands were played to their end.
    pub hands: u32,
    /// Who dealt the last of them.
    pub dealer: Seat,
    /// How often the blinds have grown.
    pub level: u32,
    /// How long these blinds were played.
    pub level_ms: u64,
    /// In the order in which they came.
    pub people: Vec<Person>,
}

/// Somebody who sat down at some time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub member: MemberId,
    /// At the table, or kept for when they sit down again.
    pub chips: u64,
    /// What they had when a new game began. Nobody plays with it any more.
    pub aside: u64,
    pub bought_in: u64,
    pub buy_ins: u32,
    /// The buy-in of the game that is played.
    pub stake: Stake,
    pub place: Option<Place>,
}

/// What became of the last buy-in. Each game begins with one of everybody who
/// plays it, which is never the second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stake {
    /// They have not bought in since this game began.
    None,
    /// They have played no hand since.
    Unplayed,
    Played,
}

/// Where somebody sits. All but the seat is of this run alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub seat: Seat,
    /// How many turns they let pass since they last acted in one.
    #[serde(skip)]
    pub missed: u32,
    /// Since when they are away.
    #[serde(skip)]
    pub away_since: Option<u64>,
    /// How long they have sat here without chips while others could play, or
    /// while no seat was free.
    #[serde(skip)]
    pub out_ms: u64,
    /// They left in the middle of a hand: until it is over the seat is theirs.
    #[serde(skip)]
    pub leaves: bool,
}

impl Session {
    pub fn new(now: u64) -> Self {
        Self {
            since_ms: now,
            hands: 0,
            dealer: LAST_SEAT,
            level: 0,
            level_ms: 0,
            people: Vec::new(),
        }
    }

    pub fn person(&self, member: MemberId) -> Option<&Person> {
        self.people.iter().find(|person| person.member == member)
    }

    pub fn person_mut(&mut self, member: MemberId) -> Option<&mut Person> {
        self.people
            .iter_mut()
            .find(|person| person.member == member)
    }

    /// Everybody who sits, with their place.
    pub fn sitting(&self) -> impl Iterator<Item = (&Person, &Place)> {
        let people = self.people.iter();
        people.filter_map(|person| Some((person, person.place.as_ref()?)))
    }

    pub fn at(&self, seat: Seat) -> Option<&Person> {
        let mut sitting = self.sitting();
        let found = sitting.find(|(_, place)| place.seat == seat);
        found.map(|(person, _)| person)
    }

    /// As it goes into the file. Who got up in the middle of a hand sits there
    /// no more: that hand does not exist for the next run.
    pub fn to_keep(&self) -> Self {
        let mut kept = self.clone();
        for person in &mut kept.people {
            person.place.take_if(|place| place.leaves);
        }
        kept
    }

    /// Whether a session can be so. What is read from a file is asked this
    /// before it is played with.
    pub fn is_sound(&self) -> bool {
        let members: BTreeSet<_> = self.people.iter().map(|person| person.member).collect();
        let seats: BTreeSet<_> = self.sitting().map(|(_, place)| place.seat).collect();
        let sum = |of: fn(&Person) -> u64| -> u128 {
            self.people
                .iter()
                .map(|person| u128::from(of(person)))
                .sum()
        };
        let bought_in = sum(|person| person.bought_in);
        self.people.len() <= MAX_PEOPLE
            && members.len() == self.people.len()
            && seats.len() == self.sitting().count()
            && sum(|person| person.chips) + sum(|person| person.aside) == bought_in
            && bought_in <= u128::from(MOST_CHIPS)
            && self.people.iter().all(Person::has_what_they_staked)
            && self.level <= LAST_LEVEL
    }
}

impl Person {
    pub fn new(member: MemberId) -> Self {
        Self {
            member,
            chips: 0,
            aside: 0,
            bought_in: 0,
            buy_ins: 0,
            stake: Stake::None,
            place: None,
        }
    }

    fn has_what_they_staked(&self) -> bool {
        match self.stake {
            Stake::None => self.chips == 0,
            Stake::Unplayed => self.chips > 0,
            Stake::Played => true,
        }
    }

    /// The one way in which chips come to the table.
    pub fn buy_in(&mut self, stack: u64) {
        self.chips += stack;
        self.bought_in += stack;
        self.buy_ins += 1;
        self.stake = Stake::Unplayed;
        if let Some(place) = &mut self.place {
            place.out_ms = 0;
        }
    }

    /// Won or lost, without a hand that runs. No sum of chips is near the end
    /// of an `i64`: [`MOST_CHIPS`] of them would take a buy-in every second for
    /// 285 years.
    pub fn balance(&self) -> i64 {
        (self.chips + self.aside) as i64 - self.bought_in as i64
    }

    /// Is dealt the next hand.
    pub fn can_play(&self) -> bool {
        let is_there = |place: &Place| place.away_since.is_none() && !place.leaves;
        self.chips > 0 && self.place.as_ref().is_some_and(is_there)
    }
}

impl Place {
    pub fn new(seat: Seat) -> Self {
        Self {
            seat,
            missed: 0,
            away_since: None,
            out_ms: 0,
            leaves: false,
        }
    }
}
