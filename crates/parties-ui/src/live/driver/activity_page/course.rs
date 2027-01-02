//! How far a page is, as the window says it, from how the engine says it stands:
//! without an engine, a window or a clock of its own.
//!
//! The engine brings a page back as often as it takes, and says nothing of how
//! long that is. Here it is bounded: a page that broke off and came back by
//! itself is not brought back a second time within [`AGAIN_WITHIN`], and one whose
//! party is there and does not answer is given up after [`ANSWERS_WITHIN`]. A
//! connection that was lost is no fault of the page and counts as neither, and
//! while the party starts the plugin again it is not waited for.

use std::time::{Duration, Instant};

use parties_core::{PluginPageEnd, PluginPageState};

use crate::live::view::{PageEnd, PageStage};

/// How long nothing is said of a page that is not there yet.
pub(super) const QUIET: Duration = Duration::from_millis(300);
/// How long the plugin may take to draw while the party is there.
pub(super) const ANSWERS_WITHIN: Duration = Duration::from_secs(20);
/// A page that breaks off twice within this has stopped answering.
pub(super) const AGAIN_WITHIN: Duration = Duration::from_secs(60);
/// How long it is waited, when a page broke off, for the word that it was the
/// connection.
pub(super) const CONNECTION_SAYS_SO: Duration = Duration::from_secs(1);
/// How often the bar moves while nobody knows how far it is.
const TICK: Duration = Duration::from_millis(200);

/// What of the bar is for what is fetched.
const FETCHED: f32 = 70.0;
/// The bar is never empty.
const FIRST: f32 = 3.0;
/// What is left when the code is ready and the plugin has not drawn yet.
const READY: f32 = 96.0;
/// How long code of the usual size takes to be made ready, more or less: the bar
/// is at two thirds of its way then.
const USUAL: Duration = Duration::from_secs(3);

/// How the party is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Party {
    /// The number the server gave the connection. Another one is another
    /// connection.
    pub number: u64,
    pub is_there: bool,
    /// The plugin does not run there, and its activity stays: the party starts it
    /// again. Whether that is for an update or after a fault it does not say.
    pub prepares: bool,
}

/// A page that was drawn is not live.
#[derive(Clone, Copy, Debug)]
struct Broke {
    at: Instant,
    /// It is no fault of the page, or was taken into account.
    is_settled: bool,
}

pub(super) struct Course {
    began: Instant,
    /// The connection it was live over last.
    live_over: Option<u64>,
    broke: Option<Broke>,
    /// The party was starting the plugin again since it was live last. What was
    /// drawn does not come back between that and the page.
    was_prepared: bool,
    /// When it last broke off by itself.
    last_fault: Option<Instant>,
    /// Since when the party is there and the plugin has not drawn.
    unanswered: Option<Instant>,
    /// Since when its code is made ready.
    prepares: Option<Instant>,
    /// How much of the bar was shown, in percent.
    done: f32,
}

/// How far the page is, and when to ask again though nothing happened.
pub(super) type Stands = (PageStage, Option<Instant>);

fn stopped_answering() -> Stands {
    (
        PageStage::Over(PageEnd::Page(PluginPageEnd::NoAnswer)),
        None,
    )
}

impl Course {
    pub fn new(now: Instant) -> Self {
        Self {
            began: now,
            live_over: None,
            broke: None,
            was_prepared: false,
            last_fault: None,
            unanswered: None,
            prepares: None,
            done: FIRST,
        }
    }

    pub fn goes(&mut self, state: &PluginPageState, party: Party, now: Instant) -> Stands {
        match state {
            PluginPageState::Over(end) => {
                return (PageStage::Over(PageEnd::Page(end.clone())), None);
            }
            PluginPageState::Connecting if party.is_there && !party.prepares => {
                let since = *self.unanswered.get_or_insert(now);
                if now.duration_since(since) >= ANSWERS_WITHIN {
                    return stopped_answering();
                }
            }
            _ => self.unanswered = None,
        }
        let bound = self.unanswered.map(|since| since + ANSWERS_WITHIN);
        if *state == PluginPageState::Open {
            return self.is_live(party);
        }
        let (stage, again) = match self.live_over {
            Some(number) => match self.is_away(number, party, now) {
                Ok(again) => {
                    self.was_prepared |= party.is_there && party.prepares;
                    if self.was_prepared {
                        let (stage, moves) = self.gets_ready(state, now);
                        (stage, moves.into_iter().chain(again).min())
                    } else {
                        (PageStage::Away, again)
                    }
                }
                Err(over) => return over,
            },
            None => self.gets_ready(state, now),
        };
        (stage, again.into_iter().chain(bound).min())
    }

    fn is_live(&mut self, party: Party) -> Stands {
        let broke = self.broke.take().filter(|broke| !broke.is_settled);
        let is_same = self.live_over == Some(party.number);
        if let Some(broke) = broke.filter(|_| is_same)
            && self.is_second_fault(broke.at)
        {
            return stopped_answering();
        }
        self.live_over = Some(party.number);
        self.was_prepared = false;
        (PageStage::Open, None)
    }

    /// The page was drawn, over the connection with this number, and is not live
    /// now: what was drawn stays.
    fn is_away(
        &mut self,
        number: u64,
        party: Party,
        now: Instant,
    ) -> Result<Option<Instant>, Stands> {
        let broke = self.broke.get_or_insert(Broke {
            at: now,
            is_settled: false,
        });
        if broke.is_settled {
            return Ok(None);
        }
        if !party.is_there || party.number != number {
            broke.is_settled = true;
            return Ok(None);
        }
        let says_so = broke.at + CONNECTION_SAYS_SO;
        if now < says_so {
            return Ok(Some(says_so));
        }
        broke.is_settled = true;
        let at = broke.at;
        if self.is_second_fault(at) {
            return Err(stopped_answering());
        }
        Ok(None)
    }

    fn is_second_fault(&mut self, at: Instant) -> bool {
        let last = self.last_fault.replace(at);
        last.is_some_and(|last| at.duration_since(last) < AGAIN_WITHIN)
    }

    fn gets_ready(&mut self, state: &PluginPageState, now: Instant) -> Stands {
        let (is_at, again) = match state {
            PluginPageState::Fetching { received, size } => {
                let share = *received as f32 / (*size).max(1) as f32;
                (FIRST + (FETCHED - FIRST) * share.min(1.0), None)
            }
            PluginPageState::Preparing => {
                let since = *self.prepares.get_or_insert(now);
                let took = now.duration_since(since).as_secs_f32() / USUAL.as_secs_f32();
                let share = 1.0 - (-took).exp();
                (FETCHED + (READY - FETCHED) * share, Some(now + TICK))
            }
            PluginPageState::Waiting => (FETCHED, None),
            _ => (READY, None),
        };
        self.done = self.done.max(is_at);
        let quiet = self.began + QUIET;
        if now < quiet {
            return (PageStage::Opening, Some(quiet));
        }
        let stage = PageStage::GettingReady {
            done: self.done as u8,
            waits: *state == PluginPageState::Waiting,
        };
        (stage, again)
    }
}

#[cfg(test)]
mod tests;
