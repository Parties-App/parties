//! Who sits down, gets up, goes away and comes back.

use parties_plugin::MemberId;
use poker_rules::Seat;

use super::Table;
use crate::session::{MAX_PEOPLE, Person, Place};

impl Table {
    /// Takes a free seat. Who has chips from before has those, and who has none
    /// buys in, for the first time or if one may again. Without chips they sit
    /// there until somebody presses "Play again".
    pub(super) fn sit_down(&mut self, member: MemberId, seat: Seat) {
        if !self.may_sit_down(member) || self.session.at(seat).is_some() {
            return;
        }
        if self.session.person(member).is_none() {
            self.session.people.push(Person::new(member));
        }
        let Self {
            session, settings, ..
        } = self;
        let Some(person) = session.person_mut(member) else {
            return;
        };
        let is_new = person.buy_ins == 0;
        if person.chips == 0 && (is_new || settings.buy_in_again) {
            person.buy_in(settings.stack);
        }
        person.place = Some(Place::new(seat));
        self.seats_changed();
    }

    /// Gets up, or as soon as the hand they play lets them: when it is their
    /// turn they fold, and they can win until then.
    pub(super) fn leave(&mut self, member: MemberId, now: u64) {
        let is_playing = self.is_playing(member);
        let Some(person) = self.session.person_mut(member) else {
            return;
        };
        let Some(place) = &mut person.place else {
            return;
        };
        if is_playing {
            place.leaves = true;
        } else {
            person.place = None;
        }
        self.seats_changed();
        self.fold_for_who_left(now);
    }

    pub(super) fn buy_in(&mut self, member: MemberId) {
        if !self.may_buy_in(member) {
            return;
        }
        let stack = self.settings.stack;
        if let Some(person) = self.session.person_mut(member) {
            person.buy_in(stack);
            self.seats_changed();
        }
    }

    /// Everybody who sits begins anew with the same stack. What is left of the
    /// game before, which one of them has won, is put aside and counts. The blinds
    /// begin anew too: those that ended the last game would end this one at once.
    pub(super) fn play_again(&mut self, member: MemberId) {
        if !self.may_play_again(member) {
            return;
        }
        let stack = self.settings.stack;
        for person in &mut self.session.people {
            if person.place.is_some() {
                person.aside += std::mem::take(&mut person.chips);
                person.buy_in(stack);
            }
        }
        self.session.level = 0;
        self.session.level_ms = 0;
        self.seats_changed();
    }

    /// They opened a page or pressed something.
    pub(super) fn is_here(&mut self, member: MemberId) {
        let person = self.session.person_mut(member);
        let Some(place) = person.and_then(|person| person.place.as_mut()) else {
            return;
        };
        place.missed = 0;
        if place.away_since.take().is_some() {
            self.news.other = true;
        }
    }

    /// From now on, unless they are away already.
    pub(super) fn goes_away(&mut self, member: MemberId, now: u64) {
        let person = self.session.person_mut(member);
        if let Some(place) = person.and_then(|person| person.place.as_mut()) {
            place.away_since.get_or_insert(now);
            self.news.other = true;
        }
    }

    pub(super) fn may_sit_down(&self, member: MemberId) -> bool {
        let may_come = match self.session.person(member) {
            Some(person) => person.place.is_none(),
            None => self.session.people.len() < MAX_PEOPLE,
        };
        may_come && self.session.sitting().count() < poker_rules::SEATS
    }

    /// Who plays a hand has the chips from before it, also when all of them are
    /// bet.
    pub(super) fn may_buy_in(&self, member: MemberId) -> bool {
        let person = self.session.person(member);
        let is_out = person.is_some_and(|person| person.place.is_some() && person.chips == 0);
        is_out && self.settings.buy_in_again
    }

    pub(super) fn may_play_again(&self, member: MemberId) -> bool {
        let person = self.session.person(member);
        person.is_some_and(|person| person.place.is_some()) && self.is_game_over()
    }

    /// Nobody can buy in a second time, and of those who sit no two have chips.
    /// Somebody new may still sit down and play on. It is never so in a hand that
    /// runs: two at least have chips from before it, and sit until it is over.
    pub(super) fn is_game_over(&self) -> bool {
        let sitting = self.session.sitting().count();
        let with_chips = self
            .session
            .sitting()
            .filter(|(person, _)| person.chips > 0);
        !self.settings.buy_in_again && sitting > 1 && with_chips.count() < 2
    }

    fn seats_changed(&mut self) {
        self.news.other = true;
        self.is_unsaved = true;
    }
}
