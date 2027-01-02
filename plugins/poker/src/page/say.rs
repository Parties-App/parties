//! What the bar says when it is not the turn of the user, and what they can do
//! then. The words go by what happens at the table, the buttons by what the
//! server part lets this member do: one does not wait for the other.

use parties_plugin::MemberId;
use parties_plugin::text::{Message, Text, Timed, message};
use poker_rules::{Action, Choices, Ending, SEATS, Seat};

use super::moment::Moment;
use super::motion::shares;
use super::names::{grouped, hand_in, time_left};
use crate::session::MAX_PEOPLE;
use crate::talk::{Next, Sitting};

pub struct Say {
    pub strong: Text,
    pub more: Option<Text>,
    /// At most two, the main one last.
    pub does: Vec<Does>,
    /// The time the words have in them: they are others with every second.
    pub time: Option<Timed>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    SitDown(Seat),
    Leave,
    BuyIn,
    PlayAgain,
    Back,
}

/// Words without a button.
struct Words {
    strong: Message,
    more: Option<Message>,
    time: Option<Timed>,
}

impl Words {
    fn of(strong: &str) -> Self {
        message(strong).into()
    }

    fn with(mut self, more: Message) -> Self {
        self.more = Some(more);
        self
    }

    /// With more words that have this time in them.
    fn timed(mut self, more: Message, time: Timed, now_ms: u64) -> Self {
        self.time = Some(time);
        self.with(more.text("time", time_left(&time, now_ms)))
    }
}

impl From<Message> for Words {
    fn from(strong: Message) -> Self {
        Self {
            strong,
            more: None,
            time: None,
        }
    }
}

/// `did` is what the user did in this turn, before the server part answers.
pub fn say(moment: &Moment<'_>, did: Option<Action>) -> Say {
    let words = match did {
        Some(action) => done(action, moment.own_turn()),
        None => words(moment),
    };
    Say {
        strong: words.strong.into(),
        more: words.more.map(Into::into),
        does: does(moment),
        time: words.time,
    }
}

fn done(action: Action, choices: Option<&Choices>) -> Words {
    let chips = |id, chips| message(id).text("chips", grouped(chips)).into();
    match action {
        Action::Fold => Words::of("you-fold"),
        Action::Check => Words::of("you-check"),
        Action::Call => chips("you-call", choices.map_or(0, |choices| choices.call)),
        Action::RaiseTo(to) => chips("you-raise-to", to),
    }
}

/// What this member can do that is no turn.
fn does(moment: &Moment<'_>) -> Vec<Does> {
    let you = moment.state.you;
    let Some(own) = moment.own() else {
        let free = first_free(moment).filter(|_| you.sit_down);
        return free.into_iter().map(Does::SitDown).collect();
    };
    // What one lost is told first.
    let is_told = !moment.is_deciding();
    let main = if own.away.is_some() {
        Some(Does::Back)
    } else if you.buy_in && is_told {
        Some(Does::BuyIn)
    } else if you.play_again && is_told {
        Some(Does::PlayAgain)
    } else {
        None
    };
    let is_alone = moment.state.seats.len() == 1;
    let is_out = own.chips == 0 && own.out.is_some() && is_told;
    let leaves = (main.is_some() || is_alone || is_out) && !own.leaves;
    let leaves = leaves.then_some(Does::Leave);
    leaves.into_iter().chain(main).collect()
}

fn first_free(moment: &Moment<'_>) -> Option<Seat> {
    let mut all = (0..SEATS as u8).filter_map(Seat::new);
    all.find(|seat| moment.sitting(*seat).is_none())
}

fn words(moment: &Moment<'_>) -> Words {
    let own = moment.own();
    if let Some(away) = own.and_then(|own| own.away) {
        return Words::of("you-are-away").timed(
            message("you-are-away-more"),
            away.kept,
            moment.now_ms,
        );
    }
    if moment.is_deciding() {
        return Words::of("cards-decide");
    }
    if let Some(ending) = moment.ending() {
        return result(moment, ending);
    }
    match own {
        Some(own) => to_a_player(moment, own),
        None => to_a_watcher(moment),
    }
}

/// Who won, with what, and when it goes on.
fn result(moment: &Moment<'_>, ending: &Ending) -> Words {
    let (with, called) = match ending {
        Ending::BrokenOff => return Words::of("broken-off").with(message("broken-off-more")),
        Ending::Uncontested { .. } => ("all-folded", None),
        Ending::Showdown { .. } => ("won-with", winning_hand(moment)),
    };
    let words: Words = who_wins(moment).into();
    let more = |id: &str| match called {
        Some(called) => hand_in(id, called),
        None => message(id),
    };
    match moment.state.next {
        Next::Hand(time) => {
            let id = format!("{with}-next");
            words.timed(more(&id), time, moment.now_ms)
        }
        _ => words.with(more(with)),
    }
}

/// The hand that won the main pot.
pub fn winning_hand(moment: &Moment<'_>) -> Option<poker_rules::Called> {
    let share = moment.won().first()?.shares.first()?;
    share.best.map(|best| best.called)
}

/// "You win 2,160", or whoever else it is.
pub fn who_wins(moment: &Moment<'_>) -> Message {
    let member_of = |seat: Seat| -> Option<MemberId> {
        let mut players = moment.hand()?.players.iter();
        players
            .find(|player| player.seat == seat)
            .map(|one| one.member)
    };
    let won = shares(moment.won()).into_iter();
    let won = won.filter_map(|(seat, chips)| Some((member_of(seat)?, grouped(chips))));
    let won: Vec<_> = won.collect();
    match &won[..] {
        [(member, chips)] if *member == moment.me => message("you-win").text("chips", chips),
        [(member, chips)] => message("wins").member("who", *member).text("chips", chips),
        [(one, chips), (other, its)] => message("two-win")
            .member("who", *one)
            .text("chips", chips)
            .member("other", *other)
            .text("its", its),
        all => message("many-win").number("count", all.len()),
    }
}

fn to_a_player(moment: &Moment<'_>, own: &Sitting) -> Words {
    if own.leaves {
        return Words::of("you-leave").with(message("you-leave-more"));
    }
    let out = own.out.filter(|_| own.chips == 0);
    if let Some((choices, next)) = moment.next() {
        if let Some(kept) = out {
            return out_of_chips(moment, kept);
        }
        if moment.is_all_in(own) {
            return all_in(moment, choices, next);
        }
        return is_next(moment, next);
    }
    let stack = || grouped(moment.state.terms.stack);
    if matches!(moment.state.next, Next::Game) {
        let words = Words::of("game-over");
        let mut with_chips = moment
            .state
            .seats
            .iter()
            .filter(|sitting| sitting.chips > 0);
        return match with_chips.next() {
            Some(winner) if winner.member == moment.me => {
                words.with(message("you-have-all").text("chips", stack()))
            }
            Some(winner) => words.with(
                message("has-all")
                    .member("who", winner.member)
                    .text("chips", stack()),
            ),
            None => words,
        };
    }
    if let Some(kept) = out {
        return out_of_chips(moment, kept);
    }
    between(moment)
}

/// "Nora has 0:06 to call with the last 1,880, or to fold."
fn all_in(moment: &Moment<'_>, choices: &Choices, next: MemberId) -> Words {
    let words = Words::of("you-are-all-in");
    let (Some(time), Some(sitting)) = (
        moment.hand().map(|hand| hand.time),
        moment.sitting(choices.seat),
    ) else {
        return words;
    };
    let id = if choices.call == 0 {
        "all-in-check"
    } else if choices.call >= sitting.chips {
        "all-in-last"
    } else {
        "all-in-call"
    };
    let more = message(id)
        .member("who", next)
        .text("chips", grouped(choices.call));
    words.timed(more, time, moment.now_ms)
}

/// "Nora is next.", and who of those who play lost the connection.
fn is_next(moment: &Moment<'_>, next: MemberId) -> Words {
    let words: Words = message("is-next").member("who", next).into();
    with_who_is_gone(words, moment)
}

/// The one of them whose seat is free first.
fn with_who_is_gone(words: Words, moment: &Moment<'_>) -> Words {
    let gone = moment.state.seats.iter().filter_map(|sitting| {
        let away = sitting.away.filter(|away| !away.has_page)?;
        Some((sitting.member, away.kept))
    });
    match gone.min_by_key(|(_, kept)| kept.end_ms) {
        Some((who, kept)) => {
            let more = message("lost-connection").member("who", who);
            words.timed(more, kept, moment.now_ms)
        }
        None => words,
    }
}

fn out_of_chips(moment: &Moment<'_>, kept: Timed) -> Words {
    let words = Words::of("out-of-chips");
    let buys = moment.state.terms.buy_in_again;
    let more = match (buys, kept.paused_at_ms) {
        (true, None) => "buy-in-again",
        (true, Some(_)) => "buy-in-again-waits",
        (false, None) => "no-buy-in",
        (false, Some(_)) => "no-buy-in-waits",
    };
    let more = message(more).text("chips", grouped(moment.state.terms.stack));
    words.timed(more, kept, moment.now_ms)
}

/// No hand runs, and the user has chips.
fn between(moment: &Moment<'_>) -> Words {
    match moment.state.next {
        Next::Hand(time) => {
            let time_text = time_left(&time, moment.now_ms);
            let words: Words = message("next-hand-in").text("time", time_text).into();
            let words = Words {
                time: Some(time),
                ..words
            };
            // One clock in the words is enough to look at.
            words.with(
                message("blinds")
                    .text("small", grouped(moment.state.terms.blinds.small))
                    .text("big", grouped(moment.state.terms.blinds.big)),
            )
        }
        _ if moment.state.seats.len() == 1 => {
            Words::of("you-are-first").with(message("you-are-first-more"))
        }
        _ => with_who_is_gone(Words::of("waiting").with(message("waiting-more")), moment),
    }
}

fn to_a_watcher(moment: &Moment<'_>) -> Words {
    let state = moment.state;
    let free = SEATS - state.seats.len().min(SEATS);
    let has_been_here = state
        .session
        .people
        .iter()
        .any(|balance| balance.member == moment.me);
    if state.seats.is_empty() && state.you.sit_down {
        let chips = grouped(state.terms.stack);
        return Words::of("table-open").with(message("table-open-more").text("chips", chips));
    }
    let words = Words::of("you-watch");
    if free == 0 {
        return words.with(message("no-seat-free"));
    }
    if state.you.sit_down {
        return words.with(message("seats-free").number("seats", free));
    }
    if !has_been_here && state.session.people.len() >= MAX_PEOPLE {
        return words.with(message("session-full").number("people", MAX_PEOPLE));
    }
    words.with(message("seats-for-chips"))
}
