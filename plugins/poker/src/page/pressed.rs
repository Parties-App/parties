//! What was pressed and is not answered yet.
//!
//! The server part answers with a state, and sends one for everything else that
//! happens at the table as well. So a state is the answer when what was pressed
//! is no more to be had in it: it was done, somebody was faster, or it was for
//! something that is another one by now.

use parties_plugin::MemberId;

use crate::talk::{Act, Press, State};

/// The server part answers sooner. When it does not, one can press again.
const ANSWERED_MS: u64 = 3_000;

/// Something was pressed, and there is no answer yet.
#[derive(Clone, Copy)]
pub struct Pressed {
    pub press: Press,
    pub until_ms: u64,
}

impl Pressed {
    pub const fn new(press: Press, now_ms: u64) -> Self {
        Self {
            press,
            until_ms: now_ms + ANSWERED_MS,
        }
    }

    pub fn waits(&self, state: &State, me: MemberId) -> bool {
        is_to_be_had(&self.press, state, me)
    }
}

/// Whether the server part would do this in such a state, and has not done it.
pub fn is_to_be_had(press: &Press, state: &State, me: MemberId) -> bool {
    // What brings chips or a seat is for this hand and this stack alone.
    let is_as_shown = press.seen.hand == state.turn.hand && press.stack == state.terms.stack;
    let mut seats = state.seats.iter();
    match press.act {
        Act::SitDown(seat) => {
            let is_free = !seats.any(|sitting| sitting.seat == seat);
            is_as_shown && is_free && state.you.sit_down
        }
        Act::BuyIn => is_as_shown && state.you.buy_in,
        Act::PlayAgain => is_as_shown && state.you.play_again,
        Act::Play(_) => press.seen == state.turn,
        Act::Leave => seats.any(|sitting| sitting.member == me && !sitting.leaves),
        Act::Back => seats.any(|sitting| sitting.member == me && sitting.away.is_some()),
    }
}
