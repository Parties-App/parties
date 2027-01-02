//! The bar of whose turn it is: fold, check or call, raise.
//!
//! What is pressed says all it means: so much, in this turn of this hand. So
//! nothing that comes meanwhile makes another thing of it.

use parties_plugin::client::build::{
    Align, TextRole, ThemeColor, button, column, left, progress, row, share, slider, text,
};
use parties_plugin::text::{Message, Timed, message};
use poker_rules::{Action, Choices, Raise};

use super::Act;
use super::bar::{self, Form, GAP, LYING_GAP, LYING_PADDING, Room};
use super::look::{BUTTON, Thing};
use super::names::grouped;
use super::raise::{Raising, Range};
use super::table::your_turn;
use crate::talk::{self, Press};

/// How high the buttons of the amounts are, beside the table and below it.
const AMOUNT: f32 = 28.0;
const AMOUNT_FOR_A_FINGER: f32 = 44.0;
/// A bar that is narrower gives the amounts what room it can, and says less
/// around them.
const NARROW: f32 = 760.0;
/// How wide these buttons of the lying bar are. For a longer amount they are
/// wider.
const CALL: f32 = 116.0;
const RAISE: f32 = 128.0;
/// How wide the words before an amount are, with the space behind them.
const CALL_WORD: f32 = 28.0;
const RAISE_TO: f32 = 55.0;
/// The same of what stands on the amounts.
const LEAST: f32 = 35.0;
const HALF_THE_POT: f32 = 78.0;
/// "Raise to" before them, with the room behind it.
const BEFORE_AMOUNTS: f32 = 64.0;

pub struct TurnBar<'a> {
    pub choices: &'a Choices,
    pub small_blind: u64,
    pub time: Timed,
    pub raising: Raising,
    /// What goes to the server part when this is done in this turn.
    pub press: &'a dyn Fn(talk::Act) -> Press,
}

impl TurnBar<'_> {
    fn range(&self) -> Option<Range> {
        Range::of(self.choices, self.small_blind)
    }

    pub fn is_raising(&self) -> bool {
        self.raising.is_open && self.range().is_some()
    }

    fn play(&self, action: Action) -> Act {
        Act::Press((self.press)(talk::Act::Play(action)))
    }

    fn plays(&self, key: &str, words: Message, action: Action) -> Thing {
        button(words, self.play(action))
            .key(key)
            .height(BUTTON)
            .into()
    }

    fn fold(&self) -> Thing {
        self.plays("fold", message("fold"), Action::Fold)
    }

    /// The main button: it is right most often.
    fn call(&self) -> Thing {
        let (key, words, action) = match self.choices.call {
            0 => ("check", message("check"), Action::Check),
            chips => {
                let words = message("call").text("chips", grouped(chips));
                ("call", words, Action::Call)
            }
        };
        button(words, self.play(action))
            .primary()
            .key(key)
            .height(BUTTON)
            .into()
    }

    /// With too few chips to choose there is one raise.
    fn all_in(&self) -> Option<Thing> {
        let Raise::AllIn { to } = self.choices.raise else {
            return None;
        };
        let name = message("all-in-with").text("chips", grouped(to));
        let all_in = self.plays("all in", message("all-in"), Action::RaiseTo(to));
        Some(all_in.name(name))
    }

    fn raise(&self, range: &Range) -> Thing {
        let to = range.amount(self.raising.to);
        let words = message("raise-to-chips").text("chips", grouped(to));
        self.plays("raise", words, Action::RaiseTo(to))
    }

    fn slider(&self, range: &Range) -> Thing {
        let (ends, step) = range.on_slider();
        let at = range.place_of(range.amount(self.raising.to));
        let turn = self.raising.turn;
        let range = *range;
        slider(message("raise-to"), at, ends, move |place| {
            Act::RaiseTo(turn, range.amount_at(place))
        })
        .key("slider")
        .step(step)
        .width(share(1.0))
        .into()
    }

    /// Without what half the pot is called, it is not there.
    fn amounts(
        &self,
        range: &Range,
        half: Option<&str>,
        height: f32,
    ) -> impl Iterator<Item = Thing> {
        let amounts = [
            Some(("amount least", "least", range.least)),
            half.map(|half| ("amount half", half, range.half_pot)),
            Some(("amount all", "all-in", range.most)),
        ];
        amounts.into_iter().flatten().map(move |(key, words, to)| {
            button(message(words), Act::RaiseTo(self.raising.turn, to))
                .key(key)
                .height(height)
                .width(share(1.0))
                .into()
        })
    }

    /// All in one line.
    pub fn lying(&self, room: Room) -> Thing {
        let is_narrow = room.width < NARROW;
        let fold = if is_narrow { 72.0 } else { 92.0 };
        let call = room.for_amount(CALL_WORD, self.choices.call).max(CALL);
        let mut bar = vec![self.fold().width(fold), self.call().width(call)];
        if let Some(all_in) = self.all_in() {
            bar.extend([line(), all_in.width(RAISE)]);
        }
        let Some(range) = self.range() else {
            return bar::lying(room, bar);
        };
        let words = (!is_narrow).then(|| {
            text::<Act>(message("raise-to"))
                .role(TextRole::Label)
                .lines(1)
                // The slider below it is called so.
                .name("")
        });
        // As wide as the largest amount needs: it stays so while one moves the
        // slider beside it.
        let raise = room.for_amount(RAISE_TO, range.most).max(RAISE);
        let (lines, before) = if is_narrow {
            (0.0, 0.0)
        } else {
            (2.0, BEFORE_AMOUNTS)
        };
        let gaps = LYING_GAP * (3.0 + lines);
        let others = 2.0 * LYING_PADDING + fold + call + raise + gaps + lines + before;
        let each = (room.width - others - 2.0 * GAP) / 3.0;
        let half = [(HALF_THE_POT, "half-the-pot"), (LEAST, "half")];
        let mut half = half.into_iter();
        let half = half.find(|(wide, _)| room.for_words(*wide) <= each);
        let amounts = row()
            .width(share(1.0))
            .gap(GAP)
            .align(Align::Center)
            .with_all(words)
            .with_all(self.amounts(&range, half.map(|(_, words)| words), AMOUNT));
        let chooses = column()
            .width(share(1.0))
            .gap(8.0)
            .with(amounts)
            .with(self.slider(&range));
        bar.extend((!is_narrow).then(line));
        bar.extend([chooses.into(), self.raise(&range).width(raise)]);
        bar::lying(room, bar)
    }

    /// Below each other, for a place that is higher than wide.
    pub fn upright(&self, room: Room) -> Thing {
        let form = room.form;
        let mut bar = vec![self.clock()];
        let range = self.range();
        if let Some(range) = range.as_ref().filter(|_| self.raising.is_open) {
            let amounts = row().width(share(1.0)).gap(8.0).with_all(self.amounts(
                range,
                Some("half"),
                AMOUNT_FOR_A_FINGER,
            ));
            let closes = button(message("cancel"), Act::CloseRaise)
                .key("close raise")
                .icon("close")
                .bare()
                .width(BUTTON)
                .height(BUTTON);
            let raises = row()
                .width(share(1.0))
                .gap(8.0)
                .with(closes)
                .with(self.raise(range).width(share(1.0)));
            bar.push(self.slider(range));
            bar.extend((form == Form::Upright).then(|| amounts.into()));
            bar.push(raises.into());
            return bar::upright(bar::turn_height(room, true), bar);
        }
        let opens = range.map(|_| -> Thing {
            button(message("raise"), Act::OpenRaise(self.raising.turn))
                .key("open raise")
                .height(BUTTON)
                .into()
        });
        let raises = opens.or_else(|| self.all_in());
        let count = if raises.is_some() { 3 } else { 2 };
        let needs = room.for_amount(CALL_WORD, self.choices.call);
        let call = match needs > room.each(count) {
            true => self.call().width(needs),
            false => self.call().width(share(1.0)),
        };
        let buttons = row()
            .width(share(1.0))
            .gap(GAP)
            .with(self.fold().width(share(1.0)))
            .with(call)
            .with_all(raises.map(|button| button.width(share(1.0))));
        bar.push(buttons.into());
        bar::upright(bar::turn_height(room, false), bar)
    }

    /// "Your turn, 0:06", and below it how much of the time is left.
    fn clock(&self) -> Thing {
        column()
            .width(share(1.0))
            .gap(6.0)
            .align(Align::Center)
            .with(your_turn(&self.time))
            .with(
                progress("", left(self.time))
                    .name("")
                    .ink(super::look::turn())
                    .width(share(1.0))
                    .height(3.0),
            )
            .into()
    }
}

/// Between what is right most often and what costs more.
fn line() -> Thing {
    column()
        .width(1.0)
        .height(BUTTON)
        .fill(ThemeColor::Line)
        .into()
}
