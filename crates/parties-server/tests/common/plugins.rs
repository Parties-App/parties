//! Plugins in a world without a network and without files: what the network
//! part would tell it, told by the test.

use std::collections::{BTreeMap, BTreeSet};

use parties_perm::Timestamp;
use parties_plugin_api::Package;
use parties_plugin_api::manifest::PluginId;
use parties_proto::plugins::{ListedPlugin, listed};
use parties_proto::v2::{self, StatusCode, client_frame::Body, response::Payload};
use parties_server::World;
use parties_server::outcome::RemovedPlugin;
use parties_server::plugins::{Packages, PluginFacts};
use parties_testkit::TestPlugin;
use sha2::{Digest, Sha512};

use super::{Client, Harness};

/// The packages that would lie on the disk.
#[derive(Debug)]
pub struct Shelf {
    pub packages: BTreeMap<PluginId, PluginFacts>,
    /// The removed plugins whose files are not gone yet.
    pub to_remove: Vec<RemovedPlugin>,
    /// The plugins whose package the start cannot read.
    pub unreadable: BTreeSet<PluginId>,
    /// `false`: the host turned plugins off.
    pub offered: bool,
}

impl Default for Shelf {
    fn default() -> Self {
        Self {
            packages: BTreeMap::new(),
            to_remove: Vec::new(),
            unreadable: BTreeSet::new(),
            offered: true,
        }
    }
}

impl Shelf {
    /// What the start of the network part tells a world.
    pub fn serve(&self, world: &mut World, now: Timestamp) {
        if !self.offered {
            return;
        }
        let known = &world.durable().plugins;
        let installed = self.packages.values().filter(|facts| {
            let plugin = known.get(&facts.id);
            let is_it = plugin.is_some_and(|plugin| plugin.sha512 == facts.sha512);
            is_it && !self.unreadable.contains(&facts.id)
        });
        let packages = Packages {
            read: installed.cloned().collect(),
            unreadable: self.unreadable.clone(),
        };
        let gone: Vec<PluginId> = world.durable().removed_plugins.keys().cloned().collect();
        world.read_plugins();
        let outcome = world.serve_plugins(packages, &gone, now);
        assert!(outcome.storage_error.is_none());
        assert!(outcome.events.is_empty());
    }

    pub fn removed(&mut self, removed: Vec<RemovedPlugin>) {
        for removed in removed {
            self.packages.remove(&removed.plugin);
            self.to_remove.push(removed);
        }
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

    /// The files of the removed plugins are gone.
    pub fn plugin_files_gone(&mut self) {
        for removed in std::mem::take(&mut self.plugins.to_remove) {
            let outcome = self.world.plugin_files_gone(&removed.plugin, self.now);
            self.absorb(outcome);
        }
    }

    /// The plugins as a member is told of them.
    pub fn plugin_list(&mut self, by: Client) -> Vec<ListedPlugin> {
        match self.page(by, Body::ListPlugins(v2::ListPlugins {})) {
            Payload::ListPlugins(page) => listed(page).expect("within the limits"),
            other => panic!("ListPlugins answers with a list, not {other:?}"),
        }
    }

    /// Checks that a request is refused and changes nothing.
    pub fn refused_whole(&mut self, by: Client, body: Body, expected: StatusCode) -> v2::Status {
        let before = self.durable().clone();
        let entries = self.world.storage().audit_len().expect("the log");
        let status = self.refused(by, body, expected);
        assert_eq!(self.durable(), &before, "a refused request changes nothing");
        assert_eq!(
            self.world.storage().audit_len().expect("the log"),
            entries,
            "and logs nothing"
        );
        status
    }
}
