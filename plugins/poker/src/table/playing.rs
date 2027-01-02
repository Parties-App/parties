//! The hand that is played.

use parties_plugin::MemberId;
use parties_plugin::text::{Timed, timed};
use poker_rules::{Action, Deck, Event, Hand, Happened, Seat, Setup, SetupError, Viewer};

use super::{EACH_POT_MS, EACH_STREET_MS, MISSED_TURNS, PAUSE_MS, Table};
use crate::session::{Session, Stake};
use crate::talk::{Blinds, Player, Turn};

/// A hand, until its end was shown. Secret, as the [`Hand`] in it.
pub(super) struct Playing {
    pub(super) hand: Hand,
    /// Who plays it. A seat is free for somebody else as soon as the hand is
    /// over, and they are not to see the cards of who sat there.
    pub(super) players: Vec<Player>,
    /// For whoever is next; for looking at the end when it is over.
    pub(super) time: Timed,
    /// How many cards came on the table with the end.
    pub(super) run_out: u8,
    pub(super) blinds: Blinds,
    /// How long one has to act, for as long as this hand runs.
    act_ms: u64,
}

impl Playing {
    /// Through whose eyes a member sees the hand.
    pub(super) fn viewer(&self, member: MemberId) -> Viewer {
        let player = self.players.iter().find(|player| player.member == member);
        player.map_or(Viewer::Watcher, |player| Viewer::Seat(player.seat))
    }

    fn member(&self, seat: Seat) -> Option<MemberId> {
        let player = self.players.iter().find(|player| player.seat == seat);
        player.map(|player| player.member)
    }

    /// Whose turn it is.
    pub(super) fn next(&self) -> Option<MemberId> {
        self.member(self.hand.choices()?.seat)
    }
}

impl Table {
    pub(super) fn turn(&self) -> Turn {
        Turn {
            hand: self.hand,
            number: self.turns,
        }
    }

    pub(super) fn hand_runs(&self) -> bool {
        let playing = self.playing.as_ref();
        playing.is_some_and(|playing| !playing.hand.is_over())
    }

    /// Plays the hand that runs, folded or not.
    pub(super) fn is_playing(&self, member: MemberId) -> bool {
        let playing = self.playing.as_ref().filter(|_| self.hand_runs());
        playing.is_some_and(|playing| playing.viewer(member) != Viewer::Watcher)
    }

    /// Deals to everybody who can play.
    pub(super) fn deal(&mut self, deck: &Deck, now: u64) -> Result<(), SetupError> {
        let Some(dealer) = next_dealer(&self.session) else {
            return Err(SetupError::TooFewPlayers);
        };
        self.grow_blinds();
        let blinds = self.settings.blinds(self.session.level);
        let mut stacks = [None; poker_rules::SEATS];
        let mut players = Vec::new();
        for (person, place) in self.session.sitting() {
            if person.can_play() {
                stacks[place.seat.index()] = Some(person.chips);
                players.push(Player {
                    seat: place.seat,
                    member: person.member,
                });
            }
        }
        players.sort_unstable_by_key(|player| player.seat);
        let setup = Setup {
            stacks,
            dealer,
            small_blind: blinds.small,
            big_blind: blinds.big,
        };
        let (hand, happened) = Hand::start(&setup, deck)?;
        self.hand += 1;
        self.turns = 0;
        self.playing = Some(Playing {
            hand,
            players,
            time: timed(now, now),
            run_out: 0,
            blinds,
            act_ms: self.settings.act_ms,
        });
        self.goes_on(happened, now);
        Ok(())
    }

    /// Somebody acts in their turn. What they let pass before is forgotten, if
    /// they may do this.
    pub(super) fn act(&mut self, member: MemberId, action: Action, now: u64) {
        if self.play(member, action, now)
            && let Some(person) = self.session.person_mut(member)
            && let Some(place) = &mut person.place
        {
            place.missed = 0;
        }
    }

    /// Does this for somebody, and says whether it was allowed. What is not
    /// changes nothing.
    fn play(&mut self, member: MemberId, action: Action, now: u64) -> bool {
        let Some(playing) = &mut self.playing else {
            return false;
        };
        let Viewer::Seat(seat) = playing.viewer(member) else {
            return false;
        };
        let Ok(happened) = playing.hand.act(seat, action) else {
            return false;
        };
        self.turns += 1;
        self.goes_on(happened, now);
        self.fold_for_who_left(now);
        true
    }

    /// The time of whoever is next is over.
    pub(super) fn let_turn_pass(&mut self, now: u64) {
        let Some(playing) = &self.playing else {
            return;
        };
        let (Some(choices), Some(member)) = (playing.hand.choices(), playing.next()) else {
            return;
        };
        let action = match choices.call {
            0 => Action::Check,
            _ => Action::Fold,
        };
        let person = self.session.person_mut(member);
        let missed = person
            .and_then(|person| person.place.as_mut())
            .map_or(0, |place| {
                place.missed += 1;
                place.missed
            });
        if missed >= MISSED_TURNS {
            self.goes_away(member, now);
        }
        self.play(member, action, now);
    }

    /// Folds for everybody whose turn comes after they left.
    pub(super) fn fold_for_who_left(&mut self, now: u64) {
        let next = self.playing.as_ref().and_then(Playing::next);
        let Some(member) = next else {
            return;
        };
        let person = self.session.person(member);
        let place = person.and_then(|person| person.place.as_ref());
        if place.is_none_or(|place| place.leaves) {
            self.play(member, Action::Fold, now);
        }
    }

    /// A step of the hand was made: the next has their time, or it is over.
    fn goes_on(&mut self, happened: Happened, now: u64) {
        let Some(playing) = &mut self.playing else {
            return;
        };
        let end = if playing.hand.is_over() {
            playing.run_out = run_out(&playing.hand, &happened);
            now + shown_for(&playing.hand, &happened)
        } else {
            now + playing.act_ms
        };
        playing.time = timed(now, end);
        self.news.happened.append(happened);
        self.news.hand = true;
        if playing.hand.is_over() {
            settle(&mut self.session, playing);
            self.is_unsaved = true;
        }
    }
}

/// Who deals the next hand: the first to the left of the last dealer who plays.
fn next_dealer(session: &Session) -> Option<Seat> {
    session.dealer.leftwards().find(|seat| {
        let person = session.at(*seat);
        person.is_some_and(|person| person.can_play())
    })
}

/// The hand is over: what everybody has of it is theirs, and who wanted to
/// leave has left.
fn settle(session: &mut Session, playing: &Playing) {
    session.hands += 1;
    session.dealer = playing
        .hand
        .seen_by(&Happened::nothing(), Viewer::Watcher)
        .table
        .dealer;
    for (seat, chips) in playing.hand.stacks() {
        let member = playing.member(seat);
        let person = member.and_then(|member| session.person_mut(member));
        if let Some(person) = person {
            person.chips = chips;
            person.stake = Stake::Played;
            person.place.take_if(|place| place.leaves);
        }
    }
}

/// How many cards the last step brought on the table.
fn run_out(hand: &Hand, last: &Happened) -> u8 {
    let events = hand.seen_by(last, Viewer::Watcher).events.into_iter();
    let cards = events.map(|event| match event {
        Event::OnTheTable { cards, .. } => cards.len(),
        _ => 0,
    });
    // There are five at most.
    u8::try_from(cards.sum::<usize>()).unwrap_or(u8::MAX)
}

/// How long the end of a hand is shown, by what its last step brought.
fn shown_for(hand: &Hand, last: &Happened) -> u64 {
    let events = hand.seen_by(last, Viewer::Watcher).events;
    let times = |is_it: fn(&Event) -> bool| events.iter().filter(|event| is_it(event)).count();
    let pots = times(|event| matches!(event, Event::Won(_)));
    let streets = times(|event| matches!(event, Event::OnTheTable { .. }));
    PAUSE_MS + EACH_POT_MS * pots.saturating_sub(1) as u64 + EACH_STREET_MS * streets as u64
}
