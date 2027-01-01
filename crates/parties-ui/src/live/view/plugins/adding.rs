//! A plugin on its way from a file to a party, one for each session.
//!
//! It is held by session, and apart from the page: it goes on when the page or
//! the settings are closed or another party comes to the front. Each of its
//! steps ends by an answer of the driver, by what the user presses, or with the
//! session ([`AddingBook::follow_sessions`]); the driver stops what is not held
//! here any more.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use parties_core::{AddPluginError, PluginFile, PluginFileError};

use crate::live::limits::PLUGIN_READING_SAID_AFTER;
use crate::live::source::{SessionKey, Sources};
use crate::model::AddNumber;

/// A plugin on its way.
#[derive(Clone, Debug, PartialEq)]
pub struct Adding {
    pub number: AddNumber,
    pub step: AddingStep,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AddingStep {
    /// The user was asked for a file.
    Choosing,
    Reading {
        path: PathBuf,
        /// When it began, by the clock of this computer.
        since: i64,
        /// It takes so long that it is said.
        is_said: bool,
        /// The user has answered a question about it that did not hold.
        is_anew: bool,
    },
    /// The user is asked about what is in it.
    Asking {
        file: Arc<PluginFile>,
        /// The dialog was on show.
        was_shown: bool,
        /// The user answered another question and believes that the file is on
        /// its way: since when, until they are told where no page shows this.
        untold_since: Option<i64>,
    },
    /// So many percent of it were sent.
    Sending { file: Arc<PluginFile>, percent: u8 },
    /// The party has all of it: it is checked, approved and turned on.
    Arrived { file: Arc<PluginFile> },
    Failed {
        why: NotAdded,
        /// When that was.
        at: i64,
        was_shown: bool,
    },
}

/// Why a file did not become a plugin of the party, with what is tried again.
#[derive(Clone, Debug, PartialEq)]
pub enum NotAdded {
    Unread {
        path: PathBuf,
        error: PluginFileError,
    },
    Unsent {
        file: Arc<PluginFile>,
        error: AddPluginError,
    },
}

/// What is on its way, no more than one for each session there is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddingBook {
    /// The number of the last one, of any party. It never begins again, so
    /// that a late answer or a late press finds nothing of its number.
    last: u64,
    on_the_way: BTreeMap<SessionKey, Adding>,
    /// The plugin that was added last, until a list has it: that one is
    /// chosen then.
    added: BTreeMap<SessionKey, String>,
}

impl AddingBook {
    pub fn of(&self, session: SessionKey) -> Option<&Adding> {
        self.on_the_way.get(&session)
    }

    /// That of this number, as long as it is there.
    pub fn numbered(&mut self, session: SessionKey, number: AddNumber) -> Option<&mut Adding> {
        let adding = self.on_the_way.get_mut(&session);
        adding.filter(|adding| adding.number == number)
    }

    /// Begins with a number of its own, in place of what there was.
    pub fn begin(&mut self, session: SessionKey, step: AddingStep) -> AddNumber {
        self.last += 1;
        let number = AddNumber(self.last);
        self.on_the_way.insert(session, Adding { number, step });
        number
    }

    /// Nothing is held of it any more. Gives what it was.
    pub fn end(&mut self, session: SessionKey, number: AddNumber) -> Option<Adding> {
        self.numbered(session, number)?;
        self.on_the_way.remove(&session)
    }

    /// Everything that is on its way, by its number.
    pub fn numbers(&self) -> impl Iterator<Item = AddNumber> {
        self.on_the_way.values().map(|adding| adding.number)
    }

    /// A plugin was added.
    pub fn is_added(&mut self, session: SessionKey, plugin: String) {
        self.added.insert(session, plugin);
    }

    /// The plugin that was added and is not chosen yet. Nobody waits for it
    /// after this.
    pub fn take_added(&mut self, session: SessionKey) -> Option<String> {
        self.added.remove(&session)
    }

    /// Nothing is held for a session that is over.
    pub(super) fn follow_sessions(&mut self, sources: &Sources) {
        let is_there = |key: &SessionKey| sources.sessions.iter().any(|one| one.key == *key);
        self.on_the_way.retain(|key, _| is_there(key));
        self.added.retain(|key, _| is_there(key));
    }

    /// Holds no more than what `goes_on`.
    pub fn keep(&mut self, goes_on: impl Fn(SessionKey, &AddingStep) -> bool) {
        self.on_the_way
            .retain(|session, adding| goes_on(*session, &adding.step));
    }

    /// The page is open for this session, or for none. What a dialog of another
    /// one showed is answered by that: the user left it.
    pub fn leave_all_but(&mut self, front: Option<SessionKey>) {
        self.on_the_way.retain(|session, adding| {
            let (AddingStep::Asking { was_shown, .. } | AddingStep::Failed { was_shown, .. }) =
                adding.step
            else {
                return true;
            };
            !was_shown || Some(*session) == front
        });
    }

    /// When something is to be said by itself: that a file is still read, and
    /// what did not work or is asked anew where no page shows it.
    pub(super) fn next_due(&self, front: Option<SessionKey>) -> Option<i64> {
        let due = |(session, adding): (&SessionKey, &Adding)| match &adding.step {
            AddingStep::Reading {
                since,
                is_said: false,
                ..
            } => Some(said_at(*since)),
            AddingStep::Failed { at, .. } if Some(*session) != front => Some(*at),
            AddingStep::Asking { untold_since, .. } if Some(*session) != front => *untold_since,
            _ => None,
        };
        self.on_the_way.iter().filter_map(due).min()
    }

    pub(super) fn tick(&mut self, now_ms: i64) {
        for adding in self.on_the_way.values_mut() {
            if let AddingStep::Reading { since, is_said, .. } = &mut adding.step {
                *is_said |= said_at(*since) <= now_ms;
            }
        }
    }

    /// What did not work where no page shows it. It is held no longer.
    pub(super) fn take_unseen(&mut self, front: Option<SessionKey>) -> Vec<NotAdded> {
        let unseen = self.on_the_way.extract_if(.., |session, adding| {
            matches!(adding.step, AddingStep::Failed { .. }) && Some(*session) != front
        });
        let why = unseen.filter_map(|(_, adding)| match adding.step {
            AddingStep::Failed { why, .. } => Some(why),
            _ => None,
        });
        why.collect()
    }

    /// What is asked anew where no page shows it. The question waits for its
    /// page, and this is said once.
    pub(super) fn take_untold(&mut self, front: Option<SessionKey>) -> Vec<Arc<PluginFile>> {
        let unseen = self.on_the_way.iter_mut();
        let unseen = unseen.filter(|(session, _)| Some(**session) != front);
        let files = unseen.filter_map(|(_, adding)| match &mut adding.step {
            AddingStep::Asking {
                file, untold_since, ..
            } => untold_since.take().map(|_| Arc::clone(file)),
            _ => None,
        });
        files.collect()
    }
}

fn said_at(since: i64) -> i64 {
    let after = i64::try_from(PLUGIN_READING_SAID_AFTER.as_millis()).unwrap_or(i64::MAX);
    since.saturating_add(after)
}
