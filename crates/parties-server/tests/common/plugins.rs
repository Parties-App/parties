//! Plugins in a world without a network and without files: what the network
//! part would tell it, told by the test.

mod included;

use std::collections::{BTreeMap, BTreeSet};

use parties_perm::Timestamp;
use parties_plugin_api::Package;
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::world::Passage;
use parties_plugin_host::{Busy, Usage};
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{self, StatusCode, client_frame::Body, response::Payload};
use parties_server::World;
use parties_server::outcome::{IncludedInstall, LateAnswer};
use parties_server::plugins::{
    Ear, Gauge, IncludedPlugin, News, OffBecause, Packages, PluginFacts, PluginRuns, RunId,
    RunState,
};
use parties_server::world::AskingPlugin;
use parties_testkit::TestPlugin;
use sha2::{Digest, Sha512};

use super::playing::{HeldPage, LeftOpen, Playing};
use super::{Client, Harness};

/// The packages that would lie on the disk.
#[derive(Debug)]
pub struct Shelf {
    pub packages: BTreeMap<PluginId, PluginFacts>,
    /// What the world said last about who is to run, and whose files are to
    /// go.
    pub runs: PluginRuns,
    /// The plugins whose package the start cannot read.
    pub unreadable: BTreeSet<PluginId>,
    /// `false`: the host turned plugins off.
    pub offered: bool,
    /// What the next start finds in the notes of the one before; a plugin with
    /// [`OffBecause::EndedPreparing`].
    pub found: Option<(OffBecause, PluginId)>,
    /// The runs that go on.
    pub playing: BTreeMap<PluginId, Playing>,
    /// The answers to commands, until somebody looks at them.
    pub answers: Vec<LateAnswer>,
    /// What the server comes with.
    pub included: Vec<IncludedPlugin>,
    /// The one of these the network part is to install.
    pub to_install: Option<IncludedInstall>,
    /// The commands nobody waited for the answer of.
    pub left_open: Vec<LeftOpen>,
    /// All pages that were opened.
    pub pages: Vec<HeldPage>,
    /// The runs that failed and are not started again by themselves.
    pub given_up: BTreeSet<RunId>,
}

impl Default for Shelf {
    fn default() -> Self {
        Self {
            packages: BTreeMap::new(),
            runs: PluginRuns::default(),
            found: None,
            unreadable: BTreeSet::new(),
            offered: true,
            playing: BTreeMap::new(),
            answers: Vec::new(),
            included: Vec::new(),
            to_install: None,
            left_open: Vec::new(),
            pages: Vec::new(),
            given_up: BTreeSet::new(),
        }
    }
}

impl Shelf {
    /// What the start of the network part tells a world.
    pub fn serve(&mut self, world: &mut World, now: Timestamp) {
        // What ran has ended with the world before, and so has every session.
        self.playing.clear();
        self.answers.clear();
        self.to_install = None;
        self.left_open.clear();
        self.pages.clear();
        self.given_up.clear();
        if !self.offered {
            return;
        }
        let known = &world.durable().plugins;
        let installed = self.packages.values().filter(|facts| {
            let plugin = known.get(&facts.id);
            let is_it = plugin.is_some_and(|plugin| plugin.sha512 == facts.sha512);
            is_it && !self.unreadable.contains(&facts.id)
        });
        let found = |because| {
            let found = self.found.iter().find(|(found, _)| *found == because);
            found.map(|(_, plugin)| plugin.clone())
        };
        let packages = Packages {
            read: installed.cloned().collect(),
            unreadable: self.unreadable.clone(),
            ended_preparing: found(OffBecause::EndedPreparing).into_iter().collect(),
            ended_often: found(OffBecause::EndedOften).is_some(),
        };
        let gone: Vec<PluginId> = world.durable().removed_plugins.keys().cloned().collect();
        world.read_plugins();
        let outcome = world.serve_plugins(packages, &gone, now);
        assert!(outcome.storage_error.is_none());
        assert!(outcome.events.is_empty());
        assert!(outcome.plugins.is_some(), "the start says who is to run");
        world.included_plugins_read(self.included.clone());
        self.heard(outcome.plugins, outcome.answers, outcome.included);
    }

    /// What the runner of the plugins and the connections hear.
    pub fn heard(
        &mut self,
        runs: Option<PluginRuns>,
        answers: Vec<LateAnswer>,
        included: Option<IncludedInstall>,
    ) {
        self.answers.extend(answers);
        if included.is_some() {
            self.to_install = included;
        }
        let Some(runs) = runs else { return };
        for plugin in runs.gone.keys() {
            self.packages.remove(plugin);
        }
        let wanted = &runs.wanted;
        let is_wanted = |plugin: &PluginId, playing: &mut Playing| {
            wanted
                .get(plugin)
                .is_some_and(|wanted| wanted.id == playing.run)
        };
        self.playing.retain(is_wanted);
        self.runs = runs;
    }
}

/// What a package says, as the network part reads it.
pub fn facts(package: &[u8]) -> PluginFacts {
    let read = Package::read(package).expect("a package");
    PluginFacts::of(&read, Sha512::digest(package).into())
}

/// Announces a package.
pub fn announce(package: &[u8]) -> Body {
    Body::InstallPlugin(v2::InstallPlugin {
        size: package.len() as u64,
        sha512: Sha512::digest(package).to_vec().into(),
    })
}

/// A run that takes this much and hears who comes and goes with this.
pub fn runs(usage: Usage, hear: impl Fn(Passage) + Send + Sync + 'static) -> RunState {
    runs_and_hears(usage, move |news| {
        if let News::Passed(passage) = news {
            hear(passage);
        }
        Ok(())
    })
}

/// A run that takes this much and hears everything with this.
pub fn runs_and_hears(
    usage: Usage,
    hear: impl Fn(News) -> Result<(), Busy> + Send + Sync + 'static,
) -> RunState {
    RunState::Running {
        gauge: Gauge::new(move || usage),
        ear: Ear::new(hear),
    }
}

impl Harness {
    /// Installs a plugin as the network part does once every byte is there.
    pub fn install(&mut self, by: Client, plugin: &TestPlugin) -> PluginId {
        self.install_with(by, plugin, "")
            .unwrap_or_else(|status| panic!("{status:?}"))
    }

    pub fn install_with(
        &mut self,
        by: Client,
        plugin: &TestPlugin,
        reason: &str,
    ) -> Result<PluginId, v2::Status> {
        let package = plugin.pack();
        let response = self.request_with_reason(by, announce(&package), reason);
        let Some(Payload::InstallPlugin(accepted)) = response.payload else {
            return Err(response.status.expect("a refusal has a status"));
        };
        let token = accepted.upload_token[..].try_into().expect("a token");
        let ticket = self.world.plugin_ticket(by.session, &token, self.now);
        let ticket = ticket.expect("the token is good");
        assert_eq!(ticket.size, package.len() as u64);
        let facts = facts(&package);
        self.world.plugin_checked(&ticket, facts.clone())?;
        let (installed, outcome) = self.world.plugin_placed(&ticket, self.now);
        self.absorb(outcome);
        if let Ok(id) = &installed {
            self.plugins.packages.insert(id.clone(), facts);
        }
        installed
    }

    /// The run of a plugin that is wanted now.
    pub fn plugin_run(&self, plugin: &str) -> RunId {
        let mut wanted = self.plugins.runs.wanted.iter();
        let found = wanted.find(|(id, _)| id.as_str() == plugin);
        found.expect("the plugin is wanted").1.id
    }

    /// A run of a plugin asks something. `None` when nobody wants it any more.
    pub fn plugin_asks<T>(
        &mut self,
        plugin: &str,
        run: RunId,
        question: impl FnOnce(&mut AskingPlugin<'_>) -> T,
    ) -> Option<T> {
        let plugin = PluginId::parse(plugin).expect("an id");
        let (answer, outcome) = (self.world).plugin_asks(&plugin, run, self.now, question);
        self.absorb(outcome);
        answer
    }

    /// Something became of a run, as whoever runs plugins says it.
    pub fn plugin_became(&mut self, plugin: &str, run: RunId, state: RunState) {
        let plugin = PluginId::parse(plugin).expect("an id");
        self.plugins.playing.remove(&plugin);
        if matches!(state, RunState::Failed { retry_at: None, .. }) {
            self.plugins.given_up.insert(run);
        } else {
            self.plugins.given_up.remove(&run);
        }
        let state = if matches!(state, RunState::Running { .. }) {
            let (playing, state) = Playing::listen(run, state);
            self.plugins.playing.insert(plugin.clone(), playing);
            state
        } else {
            state
        };
        let outcome = (self.world).plugin_reported(&plugin, run, state, self.now);
        self.absorb(outcome);
    }

    /// The files of the removed plugins are gone.
    pub fn plugin_files_gone(&mut self) {
        for plugin in self.plugins.runs.gone.clone().into_keys() {
            let outcome = self.world.plugin_files_gone(&plugin, self.now);
            self.absorb(outcome);
        }
    }

    /// The plugins as a member is told of them.
    pub fn plugin_list(&mut self, by: Client) -> Vec<ListedPlugin> {
        self.plugin_listing(by).plugins
    }

    /// How many entries the audit log has.
    pub fn audit_len(&self) -> u64 {
        self.world.storage().audit_len().expect("the log")
    }

    /// Checks that a request is refused and changes nothing.
    pub fn refused_whole(&mut self, by: Client, body: Body, expected: StatusCode) -> v2::Status {
        let before = self.durable().clone();
        let entries = self.audit_len();
        let status = self.refused(by, body, expected);
        assert_eq!(self.durable(), &before, "a refused request changes nothing");
        assert_eq!(self.audit_len(), entries, "and logs nothing");
        status
    }
}
