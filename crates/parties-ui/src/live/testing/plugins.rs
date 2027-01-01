//! Plugins of a party made by hand.

use std::{collections::BTreeMap, sync::Arc};

use parties_perm::Permissions;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{self, PluginAbility, PluginAbilityKind, PluginState};

use super::{ME, data, one_party};
use crate::live::source::{PluginsHere, Sources};

/// The plugins of [`listed`].
pub const MUSIC: &str = "org.example.music";
pub const POKER: &str = "org.example.poker";

/// A plugin that runs, as a server lists it.
pub fn listed(id: &str, name: &str) -> ListedPlugin {
    ListedPlugin {
        info: v2::PluginInfo {
            id: id.to_owned(),
            version: "1.2.0".to_owned(),
            name: name.to_owned(),
            enabled: true,
            state: PluginState::Running as i32,
            sha512: vec![3; 64].into(),
            ..v2::PluginInfo::default()
        },
        settings: Vec::new(),
    }
}

/// One thing a plugin asks for, approved or not.
pub fn ability(kind: PluginAbilityKind, capability: &str, approved: bool) -> PluginAbility {
    PluginAbility {
        kind: kind as i32,
        capability: capability.to_owned(),
        approved,
        ..PluginAbility::default()
    }
}

/// The plugins that run, by id: another map each time.
pub fn running(ids: &[&str]) -> PluginsHere {
    let running = ids.iter().map(|id| {
        let plugin = v2::Plugin {
            id: (*id).to_owned(),
            ..v2::Plugin::default()
        };
        ((*id).to_owned(), Arc::new(plugin))
    });
    PluginsHere {
        offered: true,
        running: Arc::new(running.collect::<BTreeMap<_, _>>()),
    }
}

/// One party with plugins, which the user owns or only manages.
pub fn with_plugins(owns: bool) -> Sources {
    let mut sources = one_party();
    let party = data(&mut sources);
    party.plugins = running(&[]);
    if owns {
        party.owner_id = ME;
        party.server_permissions = Permissions::ALL;
    } else {
        party.server_permissions |= Permissions::MANAGE_SERVER;
    }
    sources
}
