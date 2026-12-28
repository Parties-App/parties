//! Windows Credential Manager, the login keychain of macOS, the
//! Keychain of iOS and the sealed file of Android, through the keyring
//! project.

#[cfg(any(windows, target_os = "ios"))]
use std::collections::HashMap;
use std::sync::Arc;

#[cfg(target_os = "android")]
use super::android::{Store, open_store};
#[cfg(target_os = "macos")]
use apple_native_keyring_store::keychain::Store;
#[cfg(target_os = "ios")]
use apple_native_keyring_store::protected::Store;

use keyring_core::api::CredentialStoreApi as _;
use keyring_core::{Entry, Error};
#[cfg(windows)]
use windows_native_keyring_store::Store;
use zeroize::{Zeroize as _, Zeroizing};

use super::KeystoreError;

pub(super) struct Inner {
    store: Arc<Store>,
    service: String,
}

impl Inner {
    pub(super) fn open(service: &str) -> Result<Self, KeystoreError> {
        #[cfg(not(target_os = "android"))]
        let open_store = Store::new;
        Ok(Self {
            store: open_store().map_err(convert)?,
            service: service.to_owned(),
        })
    }

    /// The credential of an entry. Nothing is read or written yet.
    #[cfg(any(target_os = "macos", target_os = "android"))]
    fn entry(&self, entry: &str) -> Result<Entry, KeystoreError> {
        self.store
            .build(&self.service, entry, None)
            .map_err(convert)
    }

    /// The credential of an entry. Nothing is read or written yet.
    #[cfg(target_os = "ios")]
    fn entry(&self, entry: &str) -> Result<Entry, KeystoreError> {
        // Every reconnect reads the key again, also behind a locked
        // screen while the user is in a voice room. The default,
        // `when-unlocked`, is for reading while the screen is unlocked
        // only. `this-device-only` keeps the key out of what a backup
        // brings to another device.
        let modifiers = HashMap::from([("access-policy", "after-first-unlock-this-device-only")]);
        self.store
            .build(&self.service, entry, Some(&modifiers))
            .map_err(convert)
    }

    /// The credential of an entry. Nothing is read or written yet.
    #[cfg(windows)]
    fn entry(&self, entry: &str) -> Result<Entry, KeystoreError> {
        // The name the credential has in Credential Manager.
        let target = format!("{}:{entry}", self.service);
        // `Local`: the credential stays on this machine. The default,
        // `Enterprise`, would copy it to other machines of a domain
        // with roaming profiles, where the database is not.
        let modifiers = HashMap::from([("target", target.as_str()), ("persistence", "Local")]);
        self.store
            .build(&self.service, entry, Some(&modifiers))
            .map_err(convert)
    }

    pub(super) fn put(&self, entry: &str, secret: &[u8]) -> Result<(), KeystoreError> {
        self.entry(entry)?.set_secret(secret).map_err(convert)
    }

    pub(super) fn get(&self, entry: &str) -> Result<Option<Zeroizing<Vec<u8>>>, KeystoreError> {
        match self.entry(entry)?.get_secret() {
            Ok(secret) => Ok(Some(Zeroizing::new(secret))),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(convert(error)),
        }
    }

    pub(super) fn remove(&self, entry: &str) -> Result<(), KeystoreError> {
        match self.entry(entry)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(convert(error)),
        }
    }
}

/// Turns an error of the keyring library into one of this crate.
///
/// Two of its variants carry the bytes that were read from the store.
/// They are wiped here and go no further, which is also why the
/// library's error is never kept as a source or formatted as a whole.
fn convert(error: Error) -> KeystoreError {
    match error {
        Error::NoStorageAccess(reason) => KeystoreError::NoAccess(reason.to_string()),
        Error::PlatformFailure(reason) => KeystoreError::Platform(reason.to_string()),
        Error::BadEncoding(mut bytes) | Error::BadDataFormat(mut bytes, _) => {
            bytes.zeroize();
            KeystoreError::Unreadable
        }
        Error::TooLong(what, limit) => {
            KeystoreError::Platform(format!("{what} is over the limit of {limit}"))
        }
        Error::Invalid(what, reason) => KeystoreError::Platform(format!("{what} {reason}")),
        Error::NoEntry => KeystoreError::Platform("the entry does not exist".to_owned()),
        Error::Ambiguous(entries) => KeystoreError::Platform(format!(
            "{} credentials have the name of the entry",
            entries.len()
        )),
        Error::BadStoreFormat(reason) | Error::NotSupportedByStore(reason) => {
            KeystoreError::Platform(reason)
        }
        Error::NoDefaultStore => KeystoreError::Unsupported,
        // The library may add variants; none of them is known to carry
        // a secret, and none is formatted here.
        _ => KeystoreError::Platform("unknown failure".to_owned()),
    }
}

#[cfg(all(test, target_os = "ios"))]
mod tests {
    use apple_native_keyring_store::protected::{AccessPolicy, Cred};

    use super::Inner;

    #[test]
    fn an_entry_asks_for_access_after_the_first_unlock_on_this_device_only() {
        let keystore = Inner::open("parties-store-test").expect("the store");
        let entry = keystore.entry("an-entry").expect("the entry");
        let credential: &Cred = entry.as_any().downcast_ref().expect("a protected item");
        assert_eq!(
            credential.access_policy,
            AccessPolicy::AfterFirstUnlockThisDeviceOnly
        );
        assert!(!credential.cloud_synchronize);
        assert_eq!(credential.access_group, None);
    }
}
