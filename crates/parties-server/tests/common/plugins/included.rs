//! Plugins that come with the server: what the network part would read from
//! their folder, told by the test.

use parties_plugin_api::manifest::PluginId;
use parties_proto::plugins::{PluginListing, listed};
use parties_proto::v2::{self, client_frame::Body, response::Payload};
use parties_server::plugins::IncludedPlugin;
use parties_testkit::TestPlugin;

use super::super::{Client, Harness};
use super::facts;

/// A package as it lies in the folder.
fn included(plugin: &TestPlugin) -> IncludedPlugin {
    let package = plugin.pack();
    let facts = facts(&package);
    IncludedPlugin {
        file: format!("{}.pplug", facts.id).into(),
        size: package.len() as u64,
        facts,
    }
}

impl Harness {
    /// The server comes with these from now on, also after a restart.
    pub fn comes_with(&mut self, plugins: &[TestPlugin]) {
        self.plugins.included = plugins.iter().map(included).collect();
        self.world
            .included_plugins_read(self.plugins.included.clone());
    }

    /// All a member is told of plugins.
    pub fn plugin_listing(&mut self, by: Client) -> PluginListing {
        match self.page(by, Body::ListPlugins(v2::ListPlugins::default())) {
            Payload::ListPlugins(page) => listed(page).expect("within the limits"),
            other => panic!("ListPlugins answers with a list, not {other:?}"),
        }
    }

    /// The request that adds one, by whoever has just seen the list.
    pub fn add_included(&self, plugin: &TestPlugin) -> Body {
        let facts = facts(&plugin.pack());
        let installed = self.durable().plugins.get(&facts.id);
        Body::InstallIncludedPlugin(v2::InstallIncludedPlugin {
            plugin_id: facts.id.to_string(),
            sha512: facts.sha512.to_vec().into(),
            installed_sha512: installed
                .map_or_else(Vec::new, |installed| installed.sha512.to_vec())
                .into(),
        })
    }

    /// The network part does what the world asked for, if it asked: the file is
    /// what it was.
    pub fn included_arrives(&mut self) {
        let Some(asked) = self.plugins.to_install.take() else {
            return;
        };
        let mut included = self.plugins.included.iter();
        let included = included.find(|one| one.facts.id == asked.plugin);
        let facts = included.expect("the server comes with it").facts.clone();
        assert_eq!(asked.ticket.sha512, facts.sha512);
        let placed = match self.world.plugin_checked(&asked.ticket, facts.clone()) {
            Ok(()) => {
                let (placed, outcome) = self.world.plugin_placed(&asked.ticket, self.now);
                self.absorb(outcome);
                placed.map(drop)
            }
            Err(status) => Err(status),
        };
        if placed.is_ok() {
            self.plugins.packages.insert(facts.id.clone(), facts);
        }
        let who = (asked.session, asked.request_id);
        drop(asked.ticket);
        self.included_ends(who, &asked.plugin, placed);
    }

    /// The network part says what became of one.
    pub fn included_ends(
        &mut self,
        who: (parties_proto::ids::SessionId, u32),
        plugin: &PluginId,
        placed: Result<(), v2::Status>,
    ) {
        let outcome = (self.world).included_plugin_installed(who, plugin, placed, self.now);
        self.absorb(outcome);
    }
}
