//! A plugin that comes with the server: its package lies in a folder beside the
//! program, and the owner adds it without sending anything
//! (`docs/architecture/21-plugins.md` section 6.2).

use std::collections::BTreeSet;
use std::path::PathBuf;

use parties_plugin_api::is_older;
use parties_proto::v2;

use super::{InstalledPlugin, PluginFacts};

/// What is kept of such a package: what it says and where it is, and none of
/// its bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct IncludedPlugin {
    /// What it says, with its hash.
    pub facts: PluginFacts,
    /// How many bytes it has.
    pub size: u64,
    /// Its file, which is read again when it is added.
    pub file: PathBuf,
}

impl IncludedPlugin {
    /// Whether this takes the place of another file with the same plugin: only
    /// one that is newer does.
    #[must_use]
    pub fn is_newer_than(&self, other: &Self) -> bool {
        is_older(&other.facts.version, &self.facts.version)
    }

    /// Whether it is an update of what is installed: another package, and not
    /// of an older version.
    pub(crate) fn updates(&self, installed: &InstalledPlugin) -> bool {
        installed.sha512 != self.facts.sha512 && !is_older(&self.facts.version, &installed.version)
    }

    /// The plugin as `ListPlugins` has it, for somebody with this language.
    /// `installed` is what the server has of it.
    pub(crate) fn listed(
        &self,
        installed: Option<&InstalledPlugin>,
        language: &str,
    ) -> v2::PluginIncluded {
        let facts = &self.facts;
        let none = BTreeSet::new();
        let approved = installed.map_or(&none, |installed| &installed.approved);
        v2::PluginIncluded {
            id: facts.id.to_string(),
            version: facts.version.clone(),
            name: facts.say(language, &facts.name),
            summary: facts.say(language, &facts.summary),
            publisher: facts.publisher.clone(),
            size: self.size,
            sha512: facts.sha512.to_vec().into(),
            abilities: facts.abilities_with(approved).collect(),
            replaces_installed: installed.is_some(),
        }
    }
}
