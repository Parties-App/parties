//! The runs of the plugins: what the world wants of them, and what it is told
//! of them.
//!
//! The world says with every change which plugins are to run ([`PluginRuns`]),
//! and waits for nothing. Who runs them answers with a [`RunState`], which
//! names the run it is about ([`RunId`]): the world leaves out what comes of a
//! run it no longer wants.

use core::fmt;
use std::collections::BTreeMap;
use std::sync::Arc;

use parties_perm::Timestamp;
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::world::Passage;
use parties_plugin_host::{Log, Posts, Usage};
use parties_proto::limits::CONTENT_HASH_LEN;

/// One time that a plugin was wanted. Turning it off and on, and installing
/// another package, makes a new one; starting it again after a fault does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RunId(pub u64);

/// A plugin that is to run.
#[derive(Clone, Debug)]
pub struct WantedRun {
    /// Which time this is.
    pub id: RunId,
    /// The hash of the package to run.
    pub sha512: [u8; CONTENT_HASH_LEN],
    /// Another number after every change of the settings or of the channels:
    /// the plugin is told.
    pub configuration: u64,
    /// Where it writes.
    pub log: Arc<Log>,
    /// How much it wrote into the chat lately.
    pub posts: Arc<Posts>,
}

/// The files of a removed plugin that are to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Removal {
    /// Which one this is: a plugin can be installed and removed again before
    /// anybody has looked.
    pub number: u64,
    /// The folder of the plugin stays.
    pub keep_files: bool,
}

/// All that is to be so with the plugins from now on.
#[derive(Clone, Debug, Default)]
pub struct PluginRuns {
    /// These run, and no others.
    pub wanted: BTreeMap<PluginId, WantedRun>,
    /// These were removed and their files are to go. Once they have, the world
    /// wants to hear of it
    /// ([`World::plugin_files_gone`](crate::World::plugin_files_gone)).
    pub gone: BTreeMap<PluginId, Removal>,
    /// All that the start turned off is so in the database: the next one does
    /// not have to know why.
    pub settled: bool,
}

/// What became of a wanted run.
#[derive(Clone, Debug)]
pub enum RunState {
    /// It is compiled, or waits for its turn.
    Preparing,
    /// It runs.
    Running {
        /// What it takes of the machine.
        gauge: Gauge,
        /// What hears who comes into its voice channels and leaves them. Of
        /// everything after this report nothing is left out.
        ear: Ear,
    },
    /// It does not run.
    Failed {
        /// Why, in words of ours: the plugin could put a secret into its own.
        reason: String,
        /// When it is started again; `None` for not by itself.
        retry_at: Option<Timestamp>,
    },
}

/// Says what a running plugin takes at the moment, without waiting for it.
#[derive(Clone)]
pub struct Gauge(Arc<dyn Fn() -> Usage + Send + Sync>);

impl Gauge {
    /// One that answers with this.
    pub fn new(read: impl Fn() -> Usage + Send + Sync + 'static) -> Self {
        Self(Arc::new(read))
    }

    pub(super) fn read(&self) -> Usage {
        (self.0)()
    }
}

impl fmt::Debug for Gauge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.read().fmt(f)
    }
}

/// Tells a running plugin who comes and goes, without waiting for it.
#[derive(Clone)]
pub struct Ear(Arc<dyn Fn(Passage) + Send + Sync>);

impl Ear {
    /// One that passes it on to this.
    pub fn new(hear: impl Fn(Passage) + Send + Sync + 'static) -> Self {
        Self(Arc::new(hear))
    }

    pub(crate) fn hear(&self, passage: Passage) {
        (self.0)(passage);
    }
}

impl fmt::Debug for Ear {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Ear(..)")
    }
}

/// Why the server itself turned a plugin off
/// (`docs/architecture/21-plugins.md` section 4.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffBecause {
    /// The server ended while it compiled the plugin.
    EndedPreparing,
    /// The server ended again and again while plugins ran.
    EndedOften,
}

impl OffBecause {
    /// Both, with the numbers the database has for them.
    const ALL: [(Self, i64); 2] = [(Self::EndedPreparing, 1), (Self::EndedOften, 2)];

    pub(crate) fn stored(self) -> i64 {
        let found = Self::ALL.iter().find(|(one, _)| *one == self);
        found.map_or(0, |(_, stored)| *stored)
    }

    pub(crate) fn load(stored: i64) -> Option<Self> {
        let found = Self::ALL.iter().find(|(_, number)| *number == stored);
        found.map(|(one, _)| *one)
    }

    /// The same for the owner.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::EndedPreparing => "The server ended while it prepared this plugin",
            Self::EndedOften => {
                "The server ended three times within ten minutes while plugins ran, and turned \
                 all of them off: turn them on one by one to find the one that ends it"
            }
        }
    }
}
