//! The Keys page, and the card that asks for the touch of a key a party
//! lacks.

use parties_core::key_touch::{KeyTouches, Missing, Touch};

use super::super::source::Sources;
use super::super::view::{ViewState, connected_parties};
use crate::model::{KeyKind, KeyRequest, KeyTouch, Keys, MissingKey, PartyId, TouchPhase, View};

/// The keys of the identity, and which others can be added here.
pub(super) fn keys(sources: &Sources, view: &ViewState, now_ms: i64) -> Keys {
    Keys {
        keys: sources
            .client
            .identity
            .iter()
            .flat_map(|identity| &identity.keys)
            .map(|key| key.entry(now_ms, missing(sources, view, key.id)))
            .collect(),
        offer: view.keys.offer,
        removing: view.keys.removing.clone(),
    }
}

/// How far the touch of `key` is, in the words of the window.
fn touch(sources: &Sources, view: &ViewState, connected: &[u64], key: u32) -> KeyTouch {
    let keys = &view.keys;
    KeyTouch {
        phase: match KeyTouches::touch(&keys.facts(sources, connected), key) {
            Touch::Ready => TouchPhase::Ready,
            Touch::Waits => TouchPhase::Waits,
            Touch::Asked if keys.is_kept() => TouchPhase::Answered(keys.asker),
            Touch::Asked => TouchPhase::Asked(keys.asker),
        },
        failed: keys.touches.has_failed(key),
    }
}

fn names(sources: &Sources, parties: &[u64]) -> Vec<String> {
    let name = |party: &u64| sources.party_name(*party);
    parties.iter().map(name).collect()
}

/// The parties that lack `key`, for its row.
fn missing(sources: &Sources, view: &ViewState, key: u32) -> Option<MissingKey> {
    let signed_in = connected_parties(sources);
    let facts = view.keys.facts(sources, &signed_in);
    let Missing { connected, offline } = view.keys.touches.missing(&facts, key);
    let touch = touch(sources, view, &signed_in, key);
    if connected.is_empty() && offline.is_empty() && !touch.is_under_way() {
        return None;
    }
    Some(MissingKey {
        connected: names(sources, &connected),
        offline: names(sources, &offline),
        touch,
    })
}

/// The card for the party `shown`, where one is in view and lacks a key.
pub(super) fn request(sources: &Sources, view: &ViewState, shown: View) -> Option<KeyRequest> {
    let View::Party(PartyId(party)) = shown else {
        return None;
    };
    let connected = connected_parties(sources);
    let facts = view.keys.facts(sources, &connected);
    let asked = view.keys.touches.request(&facts, party)?;
    let keys = &sources.client.identity.as_ref()?.keys;
    let mut parties = names(sources, &asked.parties).into_iter();
    let hardware_keys = keys.iter().filter(|key| key.kind == KeyKind::HardwareKey);
    Some(KeyRequest {
        key: asked.key,
        name: keys.iter().find(|key| key.id == asked.key)?.label.clone(),
        party: parties.next()?,
        more: parties.collect(),
        several_keys: hardware_keys.count() > 1,
        touch: touch(sources, view, &connected, asked.key),
    })
}
