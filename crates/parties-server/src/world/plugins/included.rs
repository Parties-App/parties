//! The plugins that come with the server (`docs/architecture/21-plugins.md`
//! section 6.2): which of them the owner can add, and how one of them is.
//!
//! The network part reads the folder once, after the start, and says here what
//! is in it. To add one it reads that file again, and from then on the package
//! takes the way of one that was sent (`install`). Nothing here installs,
//! approves or turns on a plugin by itself.

use std::collections::BTreeMap;

use parties_perm::Timestamp;
use parties_plugin_api::manifest::PluginId;
use parties_proto::ids::SessionId;
use parties_proto::plugins;
use parties_proto::request::RequestKind;
use parties_proto::v2::{self, PluginConflict};

use super::super::World;
use super::super::access::{Authorized, Reject, Reply};
use crate::outcome::{IncludedInstall, LateAnswer, Outcome};
use crate::plugins::{IncludedPlugin, PackageState};

/// What comes with the server.
#[derive(Debug, Default)]
pub(super) struct Included {
    /// The folder is still being read.
    is_reading: bool,
    plugins: BTreeMap<PluginId, IncludedPlugin>,
}

impl World {
    /// Plugins come with the server, and the network part begins to read them.
    /// Until [`World::included_plugins_read`] none of them is offered.
    pub fn read_included_plugins(&mut self) {
        if let Some(desk) = &mut self.plugins {
            desk.included.is_reading = true;
        }
    }

    /// What lies in the folder of the plugins that come with the server.
    pub fn included_plugins_read(&mut self, plugins: Vec<IncludedPlugin>) {
        if let Some(desk) = &mut self.plugins {
            let plugins = plugins.into_iter();
            desk.included = Included {
                is_reading: false,
                plugins: plugins.map(|one| (one.facts.id.clone(), one)).collect(),
            };
        }
    }

    /// Whoever asks for the list is told that more may come.
    pub(crate) fn is_reading_included(&self) -> bool {
        let desk = self.plugins.as_ref();
        desk.is_some_and(|desk| desk.included.is_reading)
    }

    /// Those the owner can add now, as `ListPlugins` has them.
    pub(super) fn included_listed(&self, language: &str) -> Vec<v2::PluginIncluded> {
        let all = self.plugins.iter();
        let all = all.flat_map(|desk| desk.included.plugins.values());
        all.filter(|included| self.can_be_added(included))
            .map(|included| {
                let installed = self.d.plugins.get(&included.facts.id);
                included.listed(installed, language)
            })
            .collect()
    }

    /// Whether one that comes with the server is new here, or an update. The
    /// very package that is installed is neither, unless the server has lost
    /// it: then there is nobody else who could bring it.
    fn can_be_added(&self, included: &IncludedPlugin) -> bool {
        let id = &included.facts.id;
        let Some(installed) = self.d.plugins.get(id) else {
            return true;
        };
        let is_lost = matches!(
            self.package_state(id),
            PackageState::Missing | PackageState::Unreadable
        );
        included.updates(installed) || (is_lost && installed.sha512 == included.facts.sha512)
    }

    /// `InstallIncludedPlugin`. The answer comes once the package is in its
    /// place.
    pub(in crate::world) fn install_included_plugin(
        &mut self,
        auth: &Authorized,
        request: &v2::InstallIncludedPlugin,
        reason: &str,
        request_id: u32,
    ) -> Result<Reply, Reject> {
        self.owner_only(auth.user(), "installs plugins")?;
        plugins::check_install_included(request)?;
        let desk = self.plugin_desk()?;
        if desk.included.is_reading {
            return Err(Reject::precondition(
                "the server has just started and is reading the plugins it comes with: \
                 try again in a moment",
            ));
        }
        let id = PluginId::parse(&request.plugin_id).ok_or_else(Reject::not_found)?;
        let included = desk.included.plugins.get(&id);
        let included = included.ok_or_else(Reject::not_found)?.clone();
        if request.sha512[..] != included.facts.sha512 {
            return Err(Reject::plugin_conflict(
                PluginConflict::PackageChanged,
                "the server comes with another package of this plugin",
            ));
        }
        let installed = self.d.plugins.get(&id);
        let installed = installed.map_or(&[][..], |installed| &installed.sha512);
        if request.installed_sha512[..] != *installed {
            return Err(Reject::plugin_conflict(
                PluginConflict::PartyChanged,
                "the server has another package of this plugin than the request says",
            ));
        }
        if !self.can_be_added(&included) {
            return Err(Reject::not_found());
        }
        let ticket = self.begin_included(auth.user(), reason, &included)?;
        self.plugin_desk()?.to_install = Some(IncludedInstall {
            ticket,
            plugin: id,
            file: included.file,
            session: auth.session(),
            request_id,
        });
        Ok(Reply::Later)
    }

    /// What became of it. Whoever asked is told, if their connection is still
    /// there. One whose file is another by now, or gone, is not offered any
    /// more: the folder is read again at the next start.
    pub fn included_plugin_installed(
        &mut self,
        asked: (SessionId, u32),
        plugin: &PluginId,
        installed: Result<(), v2::Status>,
        now: Timestamp,
    ) -> Outcome {
        self.begin(now);
        let (session, request_id) = asked;
        let status = installed.err();
        let has_changed = status
            .as_ref()
            .is_some_and(|status| status.plugin_conflict() == PluginConflict::PackageChanged);
        if has_changed && let Some(desk) = &mut self.plugins {
            desk.included.plugins.remove(plugin);
        }
        if self.sessions.contains_key(&session) {
            self.answers.push(LateAnswer {
                session,
                kind: RequestKind::InstallIncludedPlugin,
                response: v2::Response {
                    request_id,
                    status,
                    payload: None,
                },
            });
        }
        self.finish()
    }
}
