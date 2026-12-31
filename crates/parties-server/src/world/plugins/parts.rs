//! Who may fetch what of a plugin.

use parties_plugin_api::manifest::PluginId;
use parties_proto::ids::SessionId;
use parties_proto::limits::CONTENT_HASH_LEN;
use parties_proto::v2;

use super::super::World;
use super::super::access::Reject;

/// A download stream may carry a part of a plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartTicket {
    /// Whose part it is.
    pub plugin: PluginId,
    /// How long it is.
    pub size: u64,
}

impl World {
    /// A download stream of `session` asks for the part of this plugin with
    /// this hash. Every member may have the parts of what is installed at the
    /// moment, and nobody those of a version that was replaced.
    ///
    /// # Errors
    ///
    /// The status of the `refused` reply: `UNSUPPORTED` on a server without
    /// plugins, `FAILED_PRECONDITION` until it has read their packages, and
    /// `NOT_FOUND`.
    pub fn part_ticket(
        &self,
        session: SessionId,
        plugin: &str,
        sha512: &[u8; CONTENT_HASH_LEN],
    ) -> Result<PartTicket, v2::Status> {
        self.part_ticket_inner(session, plugin, sha512)
            .map_err(Reject::into_status)
    }

    /// Whether this package is the installed one of the plugin.
    #[must_use]
    pub fn has_package(&self, plugin: &PluginId, sha512: &[u8; CONTENT_HASH_LEN]) -> bool {
        let installed = self.d.plugins.get(plugin);
        installed.is_some_and(|installed| installed.sha512 == *sha512)
    }

    /// The members can fetch the parts of a plugin, or cannot because the server
    /// could not write them: its log says so, for the owner.
    pub fn parts_are_there(&mut self, plugin: &PluginId, are_there: bool) {
        if let Some(desk) = &mut self.plugins {
            desk.runs.log(plugin).note_always(if are_there {
                "the server has written the files that members fetch of the plugin"
            } else {
                "the server cannot write the files that members fetch of the plugin, and tries \
                 again: until then they have neither its icon and its texts nor its pages"
            });
        }
    }

    fn part_ticket_inner(
        &self,
        session: SessionId,
        plugin: &str,
        sha512: &[u8; CONTENT_HASH_LEN],
    ) -> Result<PartTicket, Reject> {
        self.session_user(session).ok_or_else(Reject::not_found)?;
        let desk = self.packages_read()?;
        let plugin = PluginId::parse(plugin).ok_or_else(Reject::not_found)?;
        let facts = desk.facts.get(&plugin);
        let size = facts.and_then(|facts| facts.part_len(sha512));
        size.map(|size| PartTicket { plugin, size })
            .ok_or_else(Reject::not_found)
    }
}
