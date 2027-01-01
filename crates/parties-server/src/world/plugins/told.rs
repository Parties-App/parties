//! What the clients were told of the plugins that run, and who hears of a
//! change.
//!
//! The world does this while everybody waits for it, so the work follows what
//! changed: of a plugin that runs as before no session is looked at, and of one
//! that was turned on or off somewhere each session is asked only after those
//! channels.

use std::collections::{BTreeMap, BTreeSet};

use parties_perm::ChannelId;
use parties_plugin_api::manifest::PluginId;
use parties_proto::ids::SessionId;
use parties_proto::limits::CONTENT_HASH_LEN;

/// What the clients know of a running plugin.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Told {
    pub sha512: [u8; CONTENT_HASH_LEN],
    /// Where it works. Each client knows of those it sees.
    pub channels: BTreeSet<ChannelId>,
}

impl Told {
    pub fn seen(&self, sees: impl Fn(ChannelId) -> bool) -> Vec<u64> {
        let channels = self.channels.iter().filter(|channel| sees(**channel));
        channels.map(|channel| channel.0).collect()
    }

    /// Where it was turned on or off since. `None` for another package, and for
    /// a plugin that did not run: everybody hears of it.
    fn turned(&self, before: Option<&Self>) -> Option<Vec<ChannelId>> {
        let before = before.filter(|before| before.sha512 == self.sha512)?;
        let turned = before.channels.symmetric_difference(&self.channels);
        Some(turned.copied().collect())
    }
}

/// A plugin that is new or works elsewhere, for those who see it in the same
/// channels.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Changed<'a> {
    pub plugin: &'a PluginId,
    pub channels: Vec<u64>,
    pub to: Vec<SessionId>,
}

/// What is to be said after `before`, now that `now` runs, to the sessions
/// that `hear` of plugins, each with which channels it sees. Nobody is told
/// that something changed where they do not see it.
pub(super) fn changed<'a, S: Fn(ChannelId) -> bool>(
    before: &BTreeMap<PluginId, Told>,
    now: &'a BTreeMap<PluginId, Told>,
    hear: impl Iterator<Item = (SessionId, S)> + Clone,
) -> Vec<Changed<'a>> {
    let mut changed = Vec::new();
    for (plugin, told) in now {
        let had = before.get(plugin);
        if had == Some(told) {
            continue;
        }
        let turned = told.turned(had);
        let mut alike: BTreeMap<Vec<u64>, Vec<SessionId>> = BTreeMap::new();
        for (session, sees) in hear.clone() {
            let concerns = |turned: &Vec<ChannelId>| turned.iter().any(|channel| sees(*channel));
            if turned.as_ref().is_none_or(concerns) {
                alike.entry(told.seen(&sees)).or_default().push(session);
            }
        }
        let alike = alike.into_iter();
        changed.extend(alike.map(|(channels, to)| Changed {
            plugin,
            channels,
            to,
        }));
    }
    changed
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;

    use parties_proto::limits::MAX_PLUGINS;

    use super::*;

    const SESSIONS: u64 = 200;
    /// Every plugin works in all of these.
    const CHANNELS: u64 = 100;
    /// Only the sessions with an even number see it.
    const HIDDEN: ChannelId = ChannelId(CHANNELS + 1);

    fn plugin(number: usize) -> PluginId {
        let id = format!("org.example.p{number}");
        PluginId::parse(&id).expect("the id of a plugin")
    }

    fn running() -> BTreeMap<PluginId, Told> {
        let plugins = (0..MAX_PLUGINS).map(|number| {
            let told = Told {
                sha512: [1; CONTENT_HASH_LEN],
                channels: (1..=CHANNELS).map(ChannelId).collect(),
            };
            (plugin(number), told)
        });
        plugins.collect()
    }

    /// How often a session was looked at, and asked whether it sees a channel.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Looked {
        sessions: u64,
        channels: u64,
    }

    /// How many sessions hear of the change, and what it took to find them.
    fn after(change: impl FnOnce(&mut BTreeMap<PluginId, Told>)) -> (usize, Looked) {
        let (before, mut now) = (running(), running());
        change(&mut now);
        let (sessions, channels) = (Cell::new(0), Cell::new(0));
        let hear = (0..SESSIONS).map(|session| {
            sessions.set(sessions.get() + 1);
            let asked = &channels;
            let sees = move |channel| {
                asked.set(asked.get() + 1);
                channel != HIDDEN || session % 2 == 0
            };
            (SessionId(session), sees)
        });
        let changed = changed(&before, &now, hear);
        let told = changed.iter().map(|one| one.to.len()).sum();
        let looked = Looked {
            sessions: sessions.get(),
            channels: channels.get(),
        };
        (told, looked)
    }

    /// Most of what settles the plugins changes nothing the clients know.
    #[test]
    fn of_plugins_that_run_as_before_no_session_is_looked_at() {
        let nothing = Looked {
            sessions: 0,
            channels: 0,
        };
        assert_eq!(after(|_| {}), (0, nothing));
        let stops = |now: &mut BTreeMap<_, _>| drop(now.remove(&plugin(3)));
        assert_eq!(after(stops), (0, nothing));
    }

    /// Each session once for the one plugin, and the whole list only for those
    /// who are told.
    #[test]
    fn only_the_turned_channel_decides_who_hears_of_a_plugin() {
        let turned_on = |now: &mut BTreeMap<PluginId, Told>| {
            let told = now.get_mut(&plugin(3)).expect("it runs");
            told.channels.insert(HIDDEN);
        };
        let told = SESSIONS / 2;
        let looked = Looked {
            sessions: SESSIONS,
            channels: SESSIONS + told * (CHANNELS + 1),
        };
        assert_eq!(after(turned_on), (usize::try_from(told).unwrap(), looked));
    }

    #[test]
    fn everybody_hears_of_a_plugin_of_another_package() {
        let updated = |now: &mut BTreeMap<PluginId, Told>| {
            let told = now.get_mut(&plugin(3)).expect("it runs");
            told.sha512 = [2; CONTENT_HASH_LEN];
        };
        let looked = Looked {
            sessions: SESSIONS,
            channels: SESSIONS * CHANNELS,
        };
        let all = usize::try_from(SESSIONS).unwrap();
        assert_eq!(after(updated), (all, looked));
    }
}
