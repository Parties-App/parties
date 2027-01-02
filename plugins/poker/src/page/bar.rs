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

const LYING: f32 = 96.0;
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
    pub fn height(&self, form: Form) -> f32 {
        match (self, form) {
            (_, Form::Lying) => LYING,
            (Self::Turn(bar), _) => turn_height(form, bar.is_raising()),
            (Self::Say { say, .. }, Form::Upright) if !say.does.is_empty() => UPRIGHT_ASKING,
            (_, Form::Upright) => UPRIGHT,
            (_, Form::Small) => SMALL,
        }
    }

    pub fn is_raising(&self) -> bool {
        matches!(self, Self::Turn(bar) if bar.is_raising())
    }

    pub fn drawn(&self, form: Form, width: f32) -> Thing {
        match (self, form) {
            (Self::Turn(bar), Form::Lying) => bar.lying(width),
            (Self::Turn(bar), _) => bar.upright(form),
            (Self::Say { say, stack, press }, _) => {
                says(say, *stack, *press, (form, self.height(form)))
            }
        }
    }
}

/// How high the bar of a turn is.
pub fn turn_height(form: Form, is_raising: bool) -> f32 {
    match (form, is_raising) {
        (Form::Lying, _) => LYING,
        (Form::Upright, false) => UPRIGHT,
        (Form::Upright, true) => UPRIGHT_RAISING,
        (Form::Small, false) => SMALL,
        (Form::Small, true) => SMALL_RAISING,
    }
}

/// A bar in one line.
pub fn lying(all: impl IntoIterator<Item = Thing>) -> Thing {
    row()
        .key("bar")
        .width(share(1.0))
        .height(LYING)
        .paddings(0.0, 16.0, 0.0, 16.0)
        .gap(12.0)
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
        .padding(12.0)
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
    (form, height): (Form, f32),
) -> Thing {
    let is_lying = form == Form::Lying;
    // A long name takes a line, and what comes after it is who wins how much.
    let is_alone = !is_lying && (press.is_none() || say.does.is_empty());
    let strong = text(say.strong.clone())
        .role(TextRole::Strong)
        .lines(if is_alone { 2 } else { 1 });
    let lines = if form == Form::Small { 2 } else { 3 };
    let does = press.map(|press| {
        let does = say.does.iter().enumerate();
        does.map(move |(nth, does)| {
            // The last is what most people want here.
            let is_main = nth + 1 == say.does.len() && *does != Does::Leave;
            does_it(*does, stack, press, is_main)
        })
    });
    let does = does.into_iter().flatten();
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
        return lying(std::iter::once(words.into()).chain(does));
    }
    let mut all = vec![words.into()];
    let buttons: Vec<_> = does.map(|button| button.width(share(1.0))).collect();
    if !buttons.is_empty() {
        let buttons = row().width(share(1.0)).gap(8.0).with_all(buttons);
        all.push(buttons.into());
    }
    upright(height, all)
}

fn does_it(does: Does, stack: u64, press: &dyn Fn(talk::Act) -> Press, is_main: bool) -> Thing {
    let (key, words, act) = match does {
        Does::SitDown(seat) => ("sit down", message("sit-down"), talk::Act::SitDown(seat)),
        Does::Leave => ("leave", message("leave-the-table"), talk::Act::Leave),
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
    button.into()
}
