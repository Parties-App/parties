//! What the state of a session says about a page that runs.

use parties_proto::v2::{Plugin, PluginPart};

use super::Hash;
use crate::page::PageOver;
use crate::plugin_page::PluginPageEnd;
use crate::state::{ConnectionState, DisconnectReason, SessionState};

/// The parts of a plugin a page runs on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Wanted {
    pub plugin: String,
    pub code: Hash,
    /// A plugin may have no pictures.
    pub assets: Option<Hash>,
}

/// How an activity stands.
#[derive(Debug, PartialEq)]
pub(super) enum Standing {
    /// Its plugin runs, with these parts.
    Runs(Wanted),
    /// The plugin does not run now, or the party is away.
    Waits,
    /// The activity is not there.
    Missing,
    Over(PluginPageEnd),
}

pub(super) fn standing(state: &SessionState, activity_id: u64) -> Standing {
    if let Some(reason) = reason_away(state) {
        return Standing::Over(PluginPageEnd::Left(reason));
    }
    if !state.connection.is_connected() {
        return Standing::Waits;
    }
    let plugins = &state.plugins;
    let Some(activity) = plugins.activities.get(activity_id) else {
        return Standing::Missing;
    };
    let plugin = plugins.running.get(&activity.plugin_id);
    plugin.map_or(Standing::Waits, |plugin| {
        parts_of(plugin).map_or_else(Standing::Over, Standing::Runs)
    })
}

fn parts_of(plugin: &Plugin) -> Result<Wanted, PluginPageEnd> {
    // The state keeps no plugin with another length.
    let hash = |part: &PluginPart| Hash::try_from(&part.sha512[..]);
    let hash = |part| hash(part).map_err(|_| PluginPageEnd::ServerFault);
    let code = plugin.code.as_ref().ok_or(PluginPageEnd::NoPage)?;
    Ok(Wanted {
        plugin: plugin.id.clone(),
        code: hash(code)?,
        assets: plugin.assets.as_ref().map(hash).transpose()?,
    })
}

/// Why the session is not in the party any more, if it is not.
pub(super) fn reason_away(state: &SessionState) -> Option<DisconnectReason> {
    match (&state.connection, &state.removal) {
        (ConnectionState::Disconnected(reason), _) => Some(reason.clone()),
        // The server closes the connection in a moment.
        (_, Some(removal)) => Some(DisconnectReason::Removed(removal.clone())),
        _ => None,
    }
}

/// What the end of its link is for a page. The link knows less than the state
/// may say in a moment ([`may_be_told_more`]).
pub(super) fn end_of(over: PageOver) -> PluginPageEnd {
    match over {
        PageOver::NotFound => PluginPageEnd::NotFound,
        PageOver::NotAllowed => PluginPageEnd::NotAllowed,
        PageOver::Ended => PluginPageEnd::ActivityEnded,
        PageOver::Busy => PluginPageEnd::Busy,
        PageOver::GaveUp => PluginPageEnd::GaveUp,
        PageOver::Broken => PluginPageEnd::Broken,
        PageOver::ServerFault => PluginPageEnd::ServerFault,
        PageOver::Left => PluginPageEnd::Left(DisconnectReason::Local),
        PageOver::Closed => PluginPageEnd::Closed,
    }
}

/// What is behind an end of this kind, if the state says so by now: that the
/// session is not in the party any more, or that the plugin is off.
pub(super) fn behind(
    end: &PluginPageEnd,
    state: &SessionState,
    plugin: Option<&str>,
) -> Option<PluginPageEnd> {
    if let Some(reason) = reason_away(state) {
        return Some(PluginPageEnd::Left(reason));
    }
    let runs = |plugin: &str| state.plugins.running.contains_key(plugin);
    let is_off = state.connection.is_connected() && plugin.is_some_and(|plugin| !runs(plugin));
    let has_ended = matches!(end, PluginPageEnd::ActivityEnded);
    (has_ended && is_off).then_some(PluginPageEnd::PluginEnded)
}

/// Whether something else may be behind an end of this kind.
pub(super) fn may_be_told_more(end: &PluginPageEnd) -> bool {
    matches!(
        end,
        PluginPageEnd::NotFound
            | PluginPageEnd::NotAllowed
            | PluginPageEnd::ActivityEnded
            | PluginPageEnd::Left(_)
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::state::{Removal, RemovalKind};
    use core::time::Duration;
    use parties_identity::{Host, SigningKey};
    use parties_proto::v2::{Activity, AuthOk, Ready};
    use parties_store::PartyAddress;
    use std::sync::Arc;

    const ACTIVITY: u64 = 5;

    fn part(byte: u8) -> Option<PluginPart> {
        Some(PluginPart {
            size: 10,
            sha512: vec![byte; 64].into(),
        })
    }

    /// The plugin runs and has the activity.
    pub fn playing() -> SessionState {
        let id = "org.example.cards".to_owned();
        let address = PartyAddress::new(Host::parse("voice.example.org").unwrap(), 7800);
        let accepted = AuthOk {
            user_id: 1,
            session_id: 2,
            picture_wanted: false,
        };
        let mut state = SessionState::new(
            SigningKey::from_seed(&[1; 32]).public_key(),
            address.unwrap(),
            None,
            Ready::default(),
            &accepted,
        );
        let activity = Activity {
            id: ACTIVITY,
            plugin_id: id.clone(),
            ..Activity::default()
        };
        state.plugins.activities.put(ACTIVITY, activity);
        let plugin = Plugin {
            id: id.clone(),
            code: part(1),
            assets: part(2),
            ..Plugin::default()
        };
        state.plugins.running = Arc::new([(id, Arc::new(plugin))].into());
        state
    }

    fn removal() -> Removal {
        Removal {
            kind: RemovalKind::Banned,
            reason: String::new(),
            ban_expires_at_ms: 0,
        }
    }

    #[test]
    fn an_activity_stands_as_its_plugin_and_its_party_do() {
        let state = playing();
        let Standing::Runs(parts) = standing(&state, ACTIVITY) else {
            panic!("it runs");
        };
        assert_eq!((parts.code, parts.assets), ([1; 64], Some([2; 64])));
        assert_eq!(standing(&state, 6), Standing::Missing);

        let mut other = state.clone();
        other.plugins.running = Arc::default();
        assert_eq!(standing(&other, ACTIVITY), Standing::Waits);
        // What is known of an activity while the party is away is no news.
        let mut away = SessionState {
            connection: ConnectionState::Reconnecting {
                attempt: 1,
                retry_in: Duration::ZERO,
            },
            ..state.clone()
        };
        assert_eq!(standing(&away, 6), Standing::Waits);
        away.connection = ConnectionState::Disconnected(DisconnectReason::Flapping);
        let left = PluginPageEnd::Left(DisconnectReason::Flapping);
        assert_eq!(standing(&away, ACTIVITY), Standing::Over(left));
        let mut removed = state;
        removed.removal = Some(removal());
        let left = PluginPageEnd::Left(DisconnectReason::Removed(removal()));
        assert_eq!(standing(&removed, ACTIVITY), Standing::Over(left));
    }

    #[test]
    fn every_end_of_a_link_is_an_end_of_the_page() {
        let ends = [
            (PageOver::NotFound, PluginPageEnd::NotFound),
            (PageOver::NotAllowed, PluginPageEnd::NotAllowed),
            (PageOver::Ended, PluginPageEnd::ActivityEnded),
            (PageOver::Busy, PluginPageEnd::Busy),
            (PageOver::GaveUp, PluginPageEnd::GaveUp),
            (PageOver::Broken, PluginPageEnd::Broken),
            (PageOver::ServerFault, PluginPageEnd::ServerFault),
            (PageOver::Closed, PluginPageEnd::Closed),
        ];
        for (over, end) in ends {
            assert_eq!(end_of(over), end);
        }
    }

    #[test]
    fn what_is_behind_an_end_is_said_in_its_place() {
        let mut state = playing();
        let plugin = Some("org.example.cards");
        let ended = PluginPageEnd::ActivityEnded;
        assert_eq!(behind(&ended, &state, plugin), None);
        state.plugins.running = Arc::default();
        let off = Some(PluginPageEnd::PluginEnded);
        assert_eq!(behind(&ended, &state, plugin), off);
        // Only an activity that ended ends with its plugin.
        assert_eq!(behind(&PluginPageEnd::NotAllowed, &state, plugin), None);
        state.removal = Some(removal());
        let left = PluginPageEnd::Left(DisconnectReason::Removed(removal()));
        assert_eq!(behind(&ended, &state, plugin), Some(left));
    }
}
