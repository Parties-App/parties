//! Which plugins are to run, and what became of that.
//!
//! At the end of every call that changed something about the plugins,
//! [`World::settle_plugins`] compares: a plugin that is wanted and has no run,
//! or one of another package, gets a new one; a run nobody wants is over at
//! once here, however long the plugin takes to end. The clients that know
//! plugins are told of the difference to what they were told before.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use parties_perm::{ChannelId, Timestamp};
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::{Deeds, Log, LogLine, LogSource};
use parties_proto::ids::SessionId;
use parties_proto::limits::CONTENT_HASH_LEN;
use parties_proto::plugins;
use parties_proto::v2::{self, event, response::Payload};

use super::super::World;
use super::super::access::{Authorized, Reject, Reply};
use crate::ids::PluginNumber;
use crate::outcome::Outcome;
use crate::plugins::{Gauge, PluginRuns, Removal, RunId, RunState, WantedRun};

/// The runs of all plugins, as the world sees them.
#[derive(Debug, Default)]
pub(super) struct Runs {
    /// The number the last run or removal got.
    last: u64,
    /// The plugins that are wanted.
    current: BTreeMap<PluginId, CurrentRun>,
    /// The removed plugins whose files are to go.
    removals: BTreeMap<PluginId, Removal>,
    /// What goes on over the runs of a plugin, also of one that is off.
    kept: BTreeMap<PluginId, Kept>,
    /// The running plugins as the clients know them.
    told: BTreeMap<PluginId, Told>,
    /// Something was decided that may change who is to run.
    decided: bool,
    /// A run became something else.
    reported: bool,
}

/// What the clients know of a running plugin.
#[derive(Debug)]
struct Told {
    sha512: [u8; CONTENT_HASH_LEN],
    /// Where it works. Each client knows of those it sees.
    channels: BTreeSet<ChannelId>,
}

impl Told {
    fn seen(&self, sees: impl Fn(ChannelId) -> bool) -> Vec<u64> {
        let channels = self.channels.iter().filter(|channel| sees(**channel));
        channels.map(|channel| channel.0).collect()
    }
}

/// What of a plugin outlives its runs, from the start of the server until the
/// plugin is removed.
#[derive(Debug, Default)]
struct Kept {
    log: Arc<Log>,
    deeds: Arc<Deeds>,
    folder: FolderSize,
}

/// How long the files of a plugin are.
#[derive(Debug, Default)]
struct FolderSize {
    /// What was counted while it did not run, or what the run before the last
    /// left.
    counted: Option<u64>,
    /// Of the last run, whose number stays when it is over.
    gauge: Option<Gauge>,
}

impl FolderSize {
    fn read(&self) -> Option<u64> {
        let of_the_run = self.gauge.as_ref().and_then(|gauge| gauge.read().disk);
        of_the_run.or(self.counted)
    }

    fn runs(&mut self, gauge: &Gauge) {
        self.counted = self.read();
        self.gauge = Some(gauge.clone());
    }
}

#[derive(Debug)]
struct CurrentRun {
    wanted: WantedRun,
    state: RunState,
    /// Its log says that there is no number left for its name.
    is_unnamed: bool,
}

impl Runs {
    /// The settings of the plugin are others, or its channels.
    pub(super) fn configured(&mut self, plugin: &PluginId) {
        if let Some(run) = self.current.get_mut(plugin) {
            run.wanted.configuration += 1;
            self.decided = true;
        }
    }

    /// The plugin cannot write under its name, for too many are kept. Its log
    /// says so once in a run, however often it tries.
    pub(super) fn unnamed(&mut self, plugin: &PluginId) {
        if let Some(run) = self.current.get_mut(plugin)
            && !run.is_unnamed
        {
            run.is_unnamed = true;
            run.wanted.log.note_always(
                "it cannot write into the chat: the server keeps the names of all plugins that \
                 ever did, and has no room for another",
            );
        }
    }

    /// What is said about an installed plugin, also about one that is off.
    pub(super) fn log(&mut self, plugin: &PluginId) -> &Log {
        &self.kept.entry(plugin.clone()).or_default().log
    }

    /// The plugin was removed.
    pub(super) fn forget(&mut self, plugin: &PluginId) {
        self.kept.remove(plugin);
        self.decided = true;
    }

    /// Whether something about the plugins is as it is to be has to be looked at
    /// again, though nothing was decided.
    pub(super) fn look_again(&mut self) {
        self.reported = true;
    }

    /// The run of a plugin that is wanted.
    pub(super) fn current_run(&self, plugin: &PluginId) -> Option<RunId> {
        self.current.get(plugin).map(|current| current.wanted.id)
    }

    /// Whether this is the run of the plugin that is wanted.
    pub(super) fn is_current(&self, plugin: &PluginId, run: RunId) -> bool {
        self.current_run(plugin) == Some(run)
    }

    /// Brings the runs in line with who is wanted, each with the hash of its
    /// package.
    fn want(&mut self, wanted: &BTreeMap<PluginId, [u8; CONTENT_HASH_LEN]>) {
        self.current
            .retain(|plugin, run| wanted.get(plugin) == Some(&run.wanted.sha512));
        for (plugin, sha512) in wanted {
            if self.current.contains_key(plugin) {
                continue;
            }
            self.last += 1;
            let kept = self.kept.entry(plugin.clone()).or_default();
            let wanted = WantedRun {
                id: RunId(self.last),
                sha512: *sha512,
                configuration: 0,
                log: Arc::clone(&kept.log),
                deeds: Arc::clone(&kept.deeds),
            };
            let state = RunState::Preparing;
            let run = CurrentRun {
                wanted,
                state,
                is_unnamed: false,
            };
            self.current.insert(plugin.clone(), run);
        }
    }

    /// The same for the removed plugins whose files are still there, each with
    /// whether its folder stays.
    fn remove(&mut self, removed: &BTreeMap<PluginId, bool>) {
        self.removals
            .retain(|plugin, _| removed.contains_key(plugin));
        for (plugin, keep_files) in removed {
            if self.removals.contains_key(plugin) {
                continue;
            }
            self.last += 1;
            let removal = Removal {
                number: self.last,
                keep_files: *keep_files,
            };
            self.removals.insert(plugin.clone(), removal);
        }
    }

    fn running(&self) -> BTreeMap<PluginId, [u8; CONTENT_HASH_LEN]> {
        let runs = self.current.iter();
        runs.filter(|(_, run)| matches!(run.state, RunState::Running { .. }))
            .map(|(plugin, run)| (plugin.clone(), run.wanted.sha512))
            .collect()
    }
}

impl World {
    /// Something about the plugins was decided: the end of the call sees to
    /// who is to run.
    pub(super) fn plugins_changed(&mut self) {
        if let Some(desk) = &mut self.plugins {
            desk.runs.decided = true;
        }
    }

    /// What the runs are to be from now on, if the call changed that, and
    /// tells the clients which plugins run.
    pub(in crate::world) fn settle_plugins(&mut self) -> Option<PluginRuns> {
        let desk = self.plugins.as_ref().filter(|desk| !desk.is_reading)?;
        let decided = desk.runs.decided;
        if !decided && !desk.runs.reported {
            return None;
        }
        let installed = self.d.plugins.values();
        let wanted = installed
            .filter(|plugin| plugin.is_wanted(self.package_state(&plugin.id)))
            .map(|plugin| (plugin.id.clone(), plugin.sha512))
            .collect();
        let settled = desk.unwritten.is_empty();
        let runs = &mut self.plugins.as_mut()?.runs;
        runs.want(&wanted);
        runs.remove(&self.d.removed_plugins);
        runs.decided = false;
        runs.reported = false;
        let runs = decided.then(|| PluginRuns {
            wanted: (runs.current.iter())
                .map(|(plugin, run)| (plugin.clone(), run.wanted.clone()))
                .collect(),
            gone: runs.removals.clone(),
            settled,
        });
        // Before the clients hear that the plugin does not run.
        self.settle_activities();
        self.settle_pages();
        self.settle_commands();
        self.tell_running_plugins();
        runs
    }

    /// Tells the clients that know plugins what is new about who runs, and
    /// where in the channels they see.
    fn tell_running_plugins(&mut self) {
        let Some(desk) = &mut self.plugins else {
            return;
        };
        let running = desk.runs.running().into_iter();
        let running = running.filter_map(|(plugin, sha512)| {
            let channels = self.d.plugins.get(&plugin)?.channels.clone();
            Some((plugin, Told { sha512, channels }))
        });
        let running = running.collect();
        let before = core::mem::replace(&mut desk.runs.told, running);
        let desk = &*desk;
        let hear = self.sessions.iter().filter(|(_, one)| one.told.plugins);
        let ended = before.keys().filter(|id| !desk.runs.told.contains_key(*id));
        for plugin in ended {
            let removed = v2::PluginRemoved {
                plugin_id: plugin.to_string(),
            };
            let hear = hear.clone().map(|(id, _)| *id).collect();
            self.outbox.push(event::Body::PluginRemoved(removed), hear);
        }
        for (plugin, told) in &desk.runs.told {
            let Some(facts) = desk.facts.get(plugin) else {
                continue;
            };
            let same_package = before.get(plugin).filter(|had| had.sha512 == told.sha512);
            // Nobody is told that something changed where they do not see it.
            let mut told_alike: BTreeMap<Vec<u64>, Vec<SessionId>> = BTreeMap::new();
            for (id, session) in hear.clone() {
                let seen = told.seen(|channel| session.view.sees(channel));
                let had = same_package.map(|had| had.seen(|channel| session.view.sees(channel)));
                if had.as_ref() != Some(&seen) {
                    told_alike.entry(seen).or_default().push(*id);
                }
            }
            for (channel_ids, sessions) in told_alike {
                let plugin = Some(facts.wire_in(channel_ids));
                let changed = v2::PluginChanged { plugin };
                let event = event::Body::PluginChanged(changed);
                self.outbox.push(event, sessions);
            }
        }
    }

    /// The plugins that run and work in channels `of` which this is so, for
    /// whoever `sees` these channels.
    pub(in crate::world) fn running_plugins(
        &self,
        of: impl Fn(&BTreeSet<ChannelId>) -> bool,
        sees: impl Fn(ChannelId) -> bool,
    ) -> Vec<v2::Plugin> {
        let Some(desk) = &self.plugins else {
            return Vec::new();
        };
        let told = desk.runs.told.iter();
        told.filter(|(_, told)| of(&told.channels))
            .filter_map(|(id, told)| Some(desk.facts.get(id)?.wire_in(told.seen(&sees))))
            .collect()
    }

    /// What became of the run of a plugin that is wanted.
    pub(super) fn run_state(&self, plugin: &PluginId) -> Option<&RunState> {
        let run = self.plugins.as_ref()?.runs.current.get(plugin)?;
        Some(&run.state)
    }

    /// Something became of a run. That of one nobody wants any more is left
    /// out.
    pub fn plugin_reported(
        &mut self,
        plugin: &PluginId,
        run: RunId,
        state: RunState,
        now: Timestamp,
    ) -> Outcome {
        self.begin(now);
        let desk = self.plugins.as_ref();
        if desk.is_some_and(|desk| desk.runs.is_current(plugin, run)) {
            // Whatever became of it, the run that knew them is no more.
            self.pages_restart(plugin);
        }
        let runs = self.plugins.as_mut().map(|desk| &mut desk.runs);
        if let Some(runs) = runs
            && let Some(current) = runs.current.get_mut(plugin)
            && current.wanted.id == run
        {
            let begins = matches!(state, RunState::Running { .. });
            if let RunState::Running { gauge, .. } = &state {
                runs.kept
                    .entry(plugin.clone())
                    .or_default()
                    .folder
                    .runs(gauge);
            }
            current.state = state;
            runs.reported = true;
            if begins {
                self.resume_activities(plugin);
            }
        }
        self.finish()
    }

    /// The number of a plugin: one that was removed and added again has another.
    pub fn plugin_number(&self, plugin: &PluginId) -> Option<PluginNumber> {
        self.d.plugins.get(plugin).map(|plugin| plugin.number)
    }

    /// The files in the folder of this plugin were counted, which has this many
    /// bytes. What a run says counts more.
    pub fn plugin_folder_counted(
        &mut self,
        number: PluginNumber,
        size: u64,
        now: Timestamp,
    ) -> Outcome {
        self.begin(now);
        let mut plugins = self.d.plugins.values();
        if let Some(plugin) = plugins.find(|plugin| plugin.number == number)
            && let Some(desk) = &mut self.plugins
        {
            let kept = desk.runs.kept.entry(plugin.id.clone()).or_default();
            kept.folder.counted = Some(size);
        }
        self.finish()
    }

    /// How long the files of a plugin are, if anybody has counted them.
    pub(super) fn folder_size(&self, plugin: &PluginId) -> Option<u64> {
        let kept = self.plugins.as_ref()?.runs.kept.get(plugin)?;
        kept.folder.read()
    }

    /// `FetchPluginLog`.
    pub(in crate::world) fn fetch_plugin_log(
        &mut self,
        auth: &Authorized,
        request: &v2::FetchPluginLog,
    ) -> Result<Reply, Reject> {
        self.owner_only(auth.user(), "reads what a plugin writes")?;
        let plugin = self.plugin_named(&request.plugin_id)?;
        let kept = self.plugin_desk()?.runs.kept.get(&plugin.id);
        let lines = kept.map(|kept| kept.log.lines()).unwrap_or_default();
        let lines = lines.into_iter().map(wire_line).collect();
        Ok(Reply::from(Payload::FetchPluginLog(plugins::log(lines))))
    }
}

fn wire_line(line: LogLine) -> v2::PluginLogLine {
    let source = match line.source {
        LogSource::Output => v2::PluginLogSource::Output,
        LogSource::Error => v2::PluginLogSource::Error,
        LogSource::Host => v2::PluginLogSource::Server,
    };
    let at = line.at.duration_since(UNIX_EPOCH).unwrap_or_default();
    v2::PluginLogLine {
        at_ms: u64::try_from(at.as_millis()).unwrap_or(u64::MAX),
        source: source.into(),
        text: line.text,
    }
}
