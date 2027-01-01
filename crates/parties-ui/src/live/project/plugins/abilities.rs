//! What a plugin may do, a row for each capability. All its places on the
//! internet share one.

use std::net::Ipv6Addr;

use parties_proto::v2::{PluginAbility as Asked, PluginAbilityKind, PluginReach};

use super::said::{line, words};
use crate::l10n::{list, row};
use crate::model::{AbilitySign, PluginAbility};
use crate::msg;

/// Whether this version can say what each of them means: only then somebody
/// can approve them.
pub(in crate::live) fn knows_all(asked: &[Asked]) -> bool {
    asked.iter().all(|one| known(one).is_some())
}

/// What an ability is, when this version can say it.
fn known(asked: &Asked) -> Option<PluginAbilityKind> {
    let kind = asked.kind();
    let says_it = match kind {
        PluginAbilityKind::Unspecified => false,
        PluginAbilityKind::Commands => !commands(asked).is_empty(),
        PluginAbilityKind::Network => {
            // A host of nothing but what nobody sees is not every host.
            let reach = asked.network.as_ref();
            reach.is_some_and(|at| at.host.is_empty() || !line(&at.host).is_empty())
        }
        _ => true,
    };
    says_it.then_some(kind)
}

/// The rows, in the order of the manifest. What an update asks for and nobody
/// approved before is new.
pub(super) fn abilities(all: &[Asked], is_update: bool) -> Vec<PluginAbility> {
    let is_new = |asked: &Asked| is_update && !asked.approved;
    let mut rows = Vec::new();
    let mut network_is_said = false;
    for asked in all {
        if known(asked) != Some(PluginAbilityKind::Network) {
            rows.push(ability(asked, is_new(asked)));
        } else if !network_is_said {
            network_is_said = true;
            let places = (all.iter())
                .filter(|one| known(one) == Some(PluginAbilityKind::Network))
                .collect::<Vec<_>>();
            let any_is_new = places.iter().any(|one| is_new(one));
            rows.push(internet(&places, any_is_new));
        }
    }
    rows
}

fn ability(asked: &Asked, is_new: bool) -> PluginAbility {
    let (sign, what, means) = match known(asked) {
        Some(PluginAbilityKind::VoicePlay) => (
            AbilitySign::Play,
            msg::plugins_may_play().to_owned(),
            msg::plugins_may_play_hint(),
        ),
        Some(PluginAbilityKind::VoiceListen) => (
            AbilitySign::Hear,
            msg::plugins_may_hear().to_owned(),
            msg::plugins_may_hear_hint(),
        ),
        Some(PluginAbilityKind::ChatPost) => (
            AbilitySign::Write,
            msg::plugins_may_write().to_owned(),
            msg::plugins_may_write_hint(),
        ),
        Some(PluginAbilityKind::ChatRead) => (
            AbilitySign::Read,
            msg::plugins_may_read().to_owned(),
            msg::plugins_may_read_hint(),
        ),
        Some(PluginAbilityKind::Commands) => (
            AbilitySign::Commands,
            msg::plugins_may_answer(&list(&commands(asked))),
            msg::plugins_may_answer_hint(),
        ),
        Some(PluginAbilityKind::Disk) => (
            AbilitySign::Files,
            msg::plugins_may_keep(&whole_megabytes(asked.disk)),
            msg::plugins_may_keep_hint(),
        ),
        Some(PluginAbilityKind::Network | PluginAbilityKind::Unspecified) | None => (
            AbilitySign::Unknown,
            words(&asked.capability),
            msg::plugins_may_unknown(),
        ),
    };
    PluginAbility {
        sign,
        what,
        means: means.to_owned(),
        is_new,
    }
}

/// "200 MB": what a plugin asks for is a whole number, and never said to be
/// less than it is.
fn whole_megabytes(bytes: u64) -> String {
    msg::common_megabytes(bytes.div_ceil(1 << 20))
}

/// "/play", for each command that has a name.
fn commands(asked: &Asked) -> Vec<String> {
    let names = asked.commands.iter().map(|name| line(name));
    names
        .filter(|name| !name.is_empty())
        .map(|name| format!("/{name}"))
        .collect()
}

/// The row of all places a plugin may reach. One that may reach every host,
/// be it only at some port or in one way, can send what it knows to anybody:
/// it is said to reach all.
fn internet(asked: &[&Asked], is_new: bool) -> PluginAbility {
    let reaches = || asked.iter().filter_map(|one| one.network.as_ref());
    let mut places: Vec<String> = Vec::new();
    for reach in reaches() {
        let place = place(reach);
        if !places.contains(&place) {
            places.push(place);
        }
    }
    let (what, means) = if reaches().any(|reach| reach.host.is_empty()) {
        (
            msg::plugins_may_reach_all().to_owned(),
            msg::plugins_may_reach_all_hint().to_owned(),
        )
    } else if let [only] = places.as_slice() {
        (
            msg::plugins_may_reach(only),
            msg::plugins_may_reach_one().to_owned(),
        )
    } else {
        let first = places.first().map_or("", String::as_str);
        (
            msg::plugins_may_reach_more(first, places.len().saturating_sub(1)),
            msg::plugins_may_reach_list(&row(&places)),
        )
    };
    PluginAbility {
        sign: AbilitySign::Internet,
        what,
        means,
        is_new,
    }
}

/// "*.example.org:443", "\[2001:db8::1\]:7800".
fn place(reach: &PluginReach) -> String {
    let host = line(&reach.host);
    let below = if reach.below { "*." } else { "" };
    match (reach.port, host.parse::<Ipv6Addr>()) {
        (0, _) => format!("{below}{host}"),
        (port, Ok(address)) => format!("{below}[{address}]:{port}"),
        (port, Err(_)) => format!("{below}{host}:{port}"),
    }
}
