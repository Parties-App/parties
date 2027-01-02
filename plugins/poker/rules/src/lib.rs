//! One hand of Texas hold'em without limit for two to nine players
//! (docs/architecture/21-plugins.md, section 11).
//!
//! A [`Hand`] is a value. It is started with a [`Setup`] and a [`Deck`], told
//! what whoever is next does ([`Hand::act`]), and asked what somebody may see
//! of it ([`Hand::seen_by`]). It has no clock, no randomness of its own, reads
//! and writes nothing, and speaks no language: what a hand is called is data
//! ([`Called`]), and the words are those of whoever shows it.
//!
//! # What is secret
//!
//! [`Hand`], [`Deck`] and [`Happened`] hold cards nobody may see yet. They stay
//! where the cards are dealt. What is sent is [`Seen`], which only
//! [`Hand::seen_by`] makes, for one [`Viewer`]. Printed for debugging, the
//! three show what a watcher sees.
//!
//! The [`Seen`] of a seat holds the cards of that seat and is for it alone: it
//! says whose it is ([`Seen::viewer`]) and goes to nobody else. Printed, it
//! leaves those cards out.
//!
//! With the feature `serde` everything in a [`Seen`] and an [`Action`] can be
//! written and read. The three that hold secrets cannot, whatever is on.
//!
//! # Somebody who leaves
//!
//! A hand knows nobody who leaves. Who does so in the middle of one keeps the
//! seat until it is their turn; then the server part folds for them. Before
//! that they can still win, when all others fold or nobody has to be asked any
//! more.
//!
//! # Rules where tables differ
//!
//! - **Opening the betting again.** The least raise is the last full raise of
//!   the street, and at least the big blind. An all-in below that is no full
//!   raise: who has acted already may then only call or fold. Several of them
//!   count together, as the Tournament Directors Association has it
//!   ("Re-Opening the Bet"): who faces at least a full raise in total since
//!   they acted may raise again.
//! - **A big blind that is short.** Who comes after it still calls the whole
//!   big blind, unless nobody else can bet any more: then what lies there.
//! - **No raise against nobody.** When all others still in are all in, one
//!   calls or folds.
//! - **Who shows.** All who are still in at the end, from the left of the
//!   dealer. Also when players are all in, the cards are shown after the last
//!   card is on the table and not before the rest is dealt.
//! - **Odd chips** of a shared pot go one each to the first winners from the
//!   left of the dealer, in each pot for itself.
//! - **No card is burned.** Nobody can mark the back of one here.
//! - **Folding** is allowed when one could check, too.

mod best;
mod card;
mod event;
mod hand;
mod pots;
mod seat;
mod setup;
mod shuffle;
mod view;

pub use best::{Best, Called, Strength};
pub use card::{Card, Rank, Suit};
pub use event::{Dealt, Event, Happened, PotWon, Share, Shown, Why};
pub use hand::{ActError, Action, Choices, Hand, HandOver, Raise, Street};
pub use pots::Pot;
pub use seat::{SEATS, Seat};
pub use setup::{MOST_CHIPS, Setup, SetupError};
pub use shuffle::{BadRandomness, Deck};
pub use view::{Ending, Own, SeatView, Seen, Stage, Table, Viewer};
