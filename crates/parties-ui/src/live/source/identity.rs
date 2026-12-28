//! The identity of this device and its keys, as the window shows them.

use parties_core::key_touch::TouchKey;
use parties_identity::Fingerprint;
use parties_store::{Identity, IdentityKey, KeyHome, Keystore, Store, StoreError, Timestamp};

use super::party_id;
use crate::live::text;
use crate::model::{KeyEntry, KeyKind, KeyStorage, MissingKey, Onboarding, RestoreIdentity};
use crate::msg;

/// The identity, as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentityData {
    /// The fingerprint of the key the client signs in with; `None` for a
    /// key whose fingerprint this version cannot compute (a credential
    /// that signs inside its hardware key).
    pub fingerprint: Option<Fingerprint>,
    /// The key is not at hand: the keystore has no entry for a key that
    /// lives on this device or in a passkey, or the hardware key was not
    /// asked in this run of the client.
    pub secret_missing: bool,
    pub storage: KeyStorage,
    /// The passkeys and hardware keys of the identity.
    pub keys: Vec<StoredKey>,
    /// The hardware keys a touch can link to the parties that lack them, the
    /// one that was added first at the front.
    pub touch_keys: Vec<TouchKey>,
}

/// One passkey or hardware key of the identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredKey {
    pub id: u32,
    pub kind: KeyKind,
    pub label: String,
    pub added_at_ms: i64,
    pub last_used_at_ms: Option<i64>,
}

impl IdentityData {
    /// Reads the identity, and whether `keystore` has its secrets.
    pub(super) fn load(store: &Store, keystore: &dyn Keystore) -> Result<Option<Self>, StoreError> {
        let Some(identity) = store.identity()? else {
            return Ok(None);
        };
        Ok(Some(Self {
            fingerprint: identity.primary.fingerprint(),
            // Whatever keeps the key brings it back: its phrase, its
            // passkey, its hardware key.
            secret_missing: matches!(
                store.secret(keystore, identity.primary.id),
                Err(StoreError::SecretMissing | StoreError::KeyLocked)
            ),
            storage: match identity.primary.home {
                KeyHome::Device => KeyStorage::Device,
                KeyHome::Passkey => KeyStorage::Passkey,
                KeyHome::HardwareKey => KeyStorage::HardwareKey,
            },
            keys: identity.keys().filter_map(StoredKey::of).collect(),
            touch_keys: touch_keys(store, keystore, &identity)?,
        }))
    }

    /// The step the window opens with when the key is not at hand: what
    /// keeps the key brings it back.
    pub fn locked_step(&self) -> Option<Onboarding> {
        if !self.secret_missing {
            return None;
        }
        let fingerprint = self
            .fingerprint
            .as_ref()
            .map(text::short_fingerprint)
            .unwrap_or_default();
        Some(Onboarding::Restore(match self.storage {
            KeyStorage::Device => RestoreIdentity::missing(fingerprint),
            KeyStorage::Passkey => RestoreIdentity::locked(fingerprint, KeyKind::Passkey),
            KeyStorage::HardwareKey => RestoreIdentity::locked(fingerprint, KeyKind::HardwareKey),
        }))
    }
}

/// The hardware keys that were added to the identity, each with the parties
/// that lack it. The key the client signs in with is none of them: a party it
/// is signed in to holds it.
fn touch_keys(
    store: &Store,
    keystore: &dyn Keystore,
    identity: &Identity,
) -> Result<Vec<TouchKey>, StoreError> {
    // A credential that signs inside its hardware key has no secret a touch
    // could give.
    let software = |key: &&IdentityKey| key.home == KeyHome::HardwareKey && key.ed25519().is_some();
    let mut keys = Vec::new();
    for key in identity.linked.iter().filter(software) {
        let Ok(id) = u32::try_from(key.id.get()) else {
            continue;
        };
        let lacking = store.parties_without_key(key.id)?;
        let lacking: Vec<_> = lacking.into_iter().filter_map(party_id).collect();
        keys.push(TouchKey {
            key: id,
            // Looked for only where it matters.
            at_hand: !lacking.is_empty() && store.secret(keystore, key.id).is_ok(),
            lacking,
        });
    }
    Ok(keys)
}

impl StoredKey {
    fn of(key: &IdentityKey) -> Option<Self> {
        let kind = match key.home {
            // The key of this device is the identity card, not a row of the
            // list.
            KeyHome::Device => return None,
            KeyHome::Passkey => KeyKind::Passkey,
            KeyHome::HardwareKey => KeyKind::HardwareKey,
        };
        Some(Self {
            id: u32::try_from(key.id.get()).ok()?,
            kind,
            label: key.label.clone(),
            added_at_ms: key.added_at.unix_millis(),
            last_used_at_ms: key.last_used_at.map(Timestamp::unix_millis),
        })
    }

    /// The row of the Keys page for this key, which the parties `missing`
    /// names lack.
    pub fn entry(&self, now_ms: i64, missing: Option<MissingKey>) -> KeyEntry {
        let added = text::date(self.added_at_ms);
        let detail = match self.last_used_at_ms {
            Some(used) => msg::key_added_used(&added, &text::ago(now_ms, used)),
            None => msg::key_added(&added),
        };
        KeyEntry {
            id: self.id,
            kind: self.kind,
            name: self.label.clone(),
            detail,
            missing,
        }
    }
}
