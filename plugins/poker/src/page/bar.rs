//! The bar below the table. It has one of two forms, [`turn`](super::turn) and
//! [`say`](super::say), and is as high with either, so the table never jumps.

use parties_plugin::client::build::{
    Align, Justify, TextRole, ThemeColor, button, column, row, share, text,
};
use parties_plugin::text::message;

use super::Act;
use super::look::{BUTTON, Thing};
use super::names::grouped;
use super::say::{Does, Say};
use super::turn::TurnBar;
use crate::talk::{self, Press};

/// How the bar lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// All in one line.
    Lying,
    Upright,
    Small,
}

/// What there is for the bar.
#[derive(Clone, Copy)]
pub struct Room {
    pub form: Form,
    pub width: f32,
    /// On a phone the words of a button are larger.
    pub is_touch: bool,
}

/// How wide the figures and the commas of an amount are on a button at most.
const DIGIT: f32 = 8.8;
const COMMA: f32 = 4.2;
/// What is beside the words of a button.
const AROUND: f32 = 30.0;
const TOUCH_WORDS: f32 = 16.0 / 13.0;
/// How wide "Buy in for" is, with the space behind it.
const BUY_IN_FOR: f32 = 65.0;

impl Room {
    /// How wide a button has to be for words that are so wide and this amount
    /// behind them. An amount that is cut reads as another one.
    pub fn for_amount(&self, words: f32, chips: u64) -> f32 {
        let figures = grouped(chips);
        let figures = figures
            .chars()
            .map(|one| if one == ',' { COMMA } else { DIGIT });
        self.for_words(words + figures.sum::<f32>())
    }

    /// The same for words without an amount.
    pub fn for_words(&self, words: f32) -> f32 {
        AROUND + words * if self.is_touch { TOUCH_WORDS } else { 1.0 }
    }

    const fn lying_height(&self) -> f32 {
        if self.is_touch {
            LYING_FOR_A_FINGER
        } else {
            LYING
        }
    }

    /// How wide each of so many buttons beside each other is, in a bar that is
    /// not lying.
    pub fn each(&self, buttons: u8) -> f32 {
        let buttons = f32::from(buttons);
        (self.width - 2.0 * PADDING - (buttons - 1.0) * GAP) / buttons
    }
}

/// At both sides of what is in a lying bar, and between it.
pub const LYING_PADDING: f32 = 16.0;
pub const LYING_GAP: f32 = 12.0;
/// Around what is in a bar that is not lying, and between its buttons.
const PADDING: f32 = 12.0;
pub const GAP: f32 = 8.0;
const LYING: f32 = 96.0;
/// On a phone: the client makes the amounts and the slider 44 high each, and they
/// stand below each other. It is so in every form of the bar, or the table would
/// jump with each turn.
const LYING_FOR_A_FINGER: f32 = 112.0;
const UPRIGHT: f32 = 148.0;
const SMALL: f32 = 112.0;
/// With buttons below what is said, of which each word counts.
const UPRIGHT_ASKING: f32 = 168.0;
/// With the slider and its buttons.
const UPRIGHT_RAISING: f32 = 220.0;
const SMALL_RAISING: f32 = 156.0;

/// What is in the bar.
pub enum Bar<'a> {
    Turn(TurnBar<'a>),
    Say {
        say: Say,
        /// What one gets for a buy-in.
        stack: u64,
        /// What goes to the server part for what one does here. None while it
        /// has not answered the last of it.
        press: Option<&'a dyn Fn(talk::Act) -> Press>,
    },
}

impl Bar<'_> {
    pub fn height(&self, room: Room) -> f32 {
        match (self, room.form) {
            (_, Form::Lying) => room.lying_height(),
            (Self::Turn(bar), _) => turn_height(room, bar.is_raising()),
            (Self::Say { say, .. }, Form::Upright) if !say.does.is_empty() => UPRIGHT_ASKING,
            (_, Form::Upright) => UPRIGHT,
            (_, Form::Small) => SMALL,
        }
    }

    pub fn is_raising(&self) -> bool {
        matches!(self, Self::Turn(bar) if bar.is_raising())
    }

    pub fn drawn(&self, room: Room) -> Thing {
        match (self, room.form) {
            (Self::Turn(bar), Form::Lying) => bar.lying(room),
            (Self::Turn(bar), _) => bar.upright(room),
            (Self::Say { say, stack, press }, _) => {
                says(say, *stack, *press, (room, self.height(room)))
            }
        }
    }
}

/// How high the bar of a turn is.
pub fn turn_height(room: Room, is_raising: bool) -> f32 {
    match (room.form, is_raising) {
        (Form::Lying, _) => room.lying_height(),
        (Form::Upright, false) => UPRIGHT,
        (Form::Upright, true) => UPRIGHT_RAISING,
        (Form::Small, false) => SMALL,
        (Form::Small, true) => SMALL_RAISING,
    }
}

/// A bar in one line.
pub fn lying(room: Room, all: impl IntoIterator<Item = Thing>) -> Thing {
    row()
        .key("bar")
        .width(share(1.0))
        .height(room.lying_height())
        .paddings(0.0, LYING_PADDING, 0.0, LYING_PADDING)
        .gap(LYING_GAP)
        .align(Align::Center)
        .fill(ThemeColor::Surface)
        .border(ThemeColor::Line)
        .radius(12.0)
        .with_all(all)
        .into()
}

/// A bar whose things are below each other.
pub fn upright(height: f32, all: impl IntoIterator<Item = Thing>) -> Thing {
    column()
        .key("bar")
        .width(share(1.0))
        .height(height)
        .padding(PADDING)
        .gap(10.0)
        .align(Align::Center)
        .justify(Justify::Between)
        .fill(ThemeColor::Surface)
        .border(ThemeColor::Line)
        .radius(12.0)
        .with_all(all)
        .into()
}

fn says(
    say: &Say,
    stack: u64,
    press: Option<&dyn Fn(talk::Act) -> Press>,
    (room, height): (Room, f32),
) -> Thing {
    let form = room.form;
    let is_lying = form == Form::Lying;
    // A long name takes a line, and what comes after it is who wins how much.
    let is_alone = !is_lying && (press.is_none() || say.does.is_empty());
    let strong = text(say.strong.clone())
        .role(TextRole::Strong)
        .lines(if is_alone { 2 } else { 1 });
    let lines = if form == Form::Small { 2 } else { 3 };
    let does = press.map(|press| buttons(say, stack, press, room));
    let does = does.unwrap_or_default();
    // Where there is little room, what one can do goes before what is said.
    let has_more = form != Form::Small || say.does.is_empty();
    let more = say
        .more
        .clone()
        .filter(|_| has_more)
        .map(|more| text::<Act>(more).ink(ThemeColor::QuietInk).lines(lines));
    let words = column()
        .width(share(1.0))
        .gap(4.0)
        .with(strong)
        .with_all(more);
    if is_lying {
        return lying(room, std::iter::once(words.into()).chain(does));
    }
    let mut all = vec![words.into()];
    if !does.is_empty() {
        let buttons = row().width(share(1.0)).gap(GAP).with_all(does);
        all.push(buttons.into());
    }
    upright(height, all)
}

/// What one can do. An amount that is long goes before what stands beside it,
/// which says less then.
fn buttons(say: &Say, stack: u64, press: &dyn Fn(talk::Act) -> Press, room: Room) -> Vec<Thing> {
    let is_lying = room.form == Form::Lying;
    let needs = room.for_amount(BUY_IN_FOR, stack);
    let is_short = say.does[..] == [Does::Leave, Does::BuyIn] && needs > room.each(2);
    let is_short = is_short && !is_lying;
    let leaves = if is_short { "leave" } else { "leave-the-table" };
    let does = say.does.iter().enumerate();
    let buttons = does.map(|(nth, does)| {
        // The last is what most people want here.
        let is_main = nth + 1 == say.does.len() && *does != Does::Leave;
        let button = does_it(*does, stack, press, leaves, is_main);
        match does {
            _ if is_lying => button,
            Does::BuyIn if is_short => button.width(needs),
            _ => button.width(share(1.0)),
        }
    });
    buttons.collect()
}

fn does_it(
    does: Does,
    stack: u64,
    press: &dyn Fn(talk::Act) -> Press,
    leaves: &str,
    is_main: bool,
) -> Thing {
    let (key, words, act) = match does {
        Does::SitDown(seat) => ("sit down", message("sit-down"), talk::Act::SitDown(seat)),
        Does::Leave => ("leave", message(leaves), talk::Act::Leave),
        Does::BuyIn => {
            let words = message("buy-in-for").text("chips", grouped(stack));
            ("buy in", words, talk::Act::BuyIn)
        }
        Does::PlayAgain => ("play again", message("play-again"), talk::Act::PlayAgain),
        Does::Back => ("back", message("i-am-here"), talk::Act::Back),
    };
    let mut button = button(words, Act::Press(press(act)))
        .key(key)
        .height(BUTTON);
    if is_main {
        button = button.primary();
    }
    if does == Does::Leave {
        button = button.name(message("leave-the-table"));
    }
    button.into()
}
