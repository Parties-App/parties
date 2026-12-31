//! What the abilities of a plugin come to when they are taken together.

use crate::v2::{PluginAbility, PluginReach, PluginTransport};

/// Whether nothing on the internet is left out: every host at every port, in
/// every way.
#[must_use]
pub fn is_all_of_the_internet(abilities: &[PluginAbility]) -> bool {
    let reaches = abilities.iter().filter_map(|one| one.network.as_ref());
    let every: Vec<PluginTransport> = reaches
        .filter(|reach| reach.host.is_empty() && reach.port == 0)
        .map(PluginReach::transport)
        .collect();
    let ways = [
        PluginTransport::Http,
        PluginTransport::Tcp,
        PluginTransport::Udp,
    ];
    ways.iter().all(|way| every.contains(way))
}
