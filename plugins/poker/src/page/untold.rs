//! What the end of a hand changed, and the page does not say yet.
//!
//! The server part says at once how a hand ended, and the page shows it when the
//! cards and the chips have come ([`Film`](super::motion::Film)). Until then
//! everything the end changed is as it was before: the balances and the number
//! of hands, the blinds and when they grow, who is out of chips, and what one may
//! press, but for what one did since. This is the one place that knows what that is; the rest of the page
//! shows the state it is given.
//!
//! What has nothing to do with the cards is told at once: who came, who left,
//! who lost the connection.

use poker_rules::Table;

use crate::talk::{Blinds, SessionState, Sitting, State, Terms, You};

/// `state` without what the end of its hand changed. `before` is what the page
/// showed then. A page that was opened since knows nothing of it, and shows
/// nothing in its place.
pub fn until_told(state: &State, before: Option<State>) -> State {
    let Some(hand) = &state.hand else {
        return state.clone();
    };
    let table = &hand.seen.table;
    let seats = state.seats.iter();
    let seats = seats.map(|sitting| {
        let had = before.iter().flat_map(|before| &before.seats);
        let mut had = had.filter(|had| had.member == sitting.member);
        Sitting {
            chips: behind(table, sitting, state).unwrap_or(sitting.chips),
            out: had.next().and_then(|had| had.out),
            ..sitting.clone()
        }
    });
    let seats = seats.collect();
    let (growth, session, you) = match before {
        Some(before) => {
            let you = still(before.you, state.you);
            (before.terms.growth, before.session, you)
        }
        None => (None, unknown(&state.session), NOTHING),
    };
    State {
        seats,
        terms: Terms {
            blinds: Blinds {
                small: table.small_blind,
                big: table.big_blind,
            },
            growth,
            ..state.terms.clone()
        },
        session,
        you,
        ..state.clone()
    }
}

const NOTHING: You = You {
    sit_down: false,
    buy_in: false,
    play_again: false,
};

/// What one might do before the end and may do now. What is new tells how the hand
/// ended; what is gone one has done since, or somebody else has, and the cards
/// have no part in it.
const fn still(before: You, now: You) -> You {
    You {
        sit_down: before.sit_down && now.sit_down,
        buy_in: before.buy_in && now.buy_in,
        play_again: before.play_again && now.play_again,
    }
}

/// The chips of somebody who played the hand. Who lost all may have bought in
/// since.
fn behind(table: &Table, sitting: &Sitting, state: &State) -> Option<u64> {
    let hand = state.hand.as_ref()?;
    let mut players = hand.players.iter();
    players.find(|player| (player.seat, player.member) == (sitting.seat, sitting.member))?;
    let mut seats = table.seats.iter();
    let view = seats.find(|view| view.seat == sitting.seat)?;
    Some(view.stack)
}

/// Since when, and how many hands. Nobody is in it, for what they have by now
/// says how the hand ended.
fn unknown(session: &SessionState) -> SessionState {
    SessionState {
        since_ms: session.since_ms,
        hands: session.hands.saturating_sub(1),
        people: Vec::new(),
    }
}
