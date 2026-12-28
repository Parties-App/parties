//! The calls of the Secret Service that may put a question to the user.
//!
//! `secret-service` makes each of them and waits for the answer in one go, so
//! that nobody can tell whether a question is open (read in 6.0.0). The
//! interface itself keeps the two apart: such a call gives a prompt, which
//! shows nothing before [`PromptProxy::prompt`]. So these calls are made here. `CreateItem` is
//! the exception: it needs the key of the session, which the crate keeps to
//! itself.

use std::collections::HashMap;

use zbus::{ObjectPath, OwnedObjectPath, Variant, proxy};

/// The label among the properties of a new keyring.
pub(super) const KEYRING_LABEL: &str = "org.freedesktop.Secret.Collection.Label";

/// The path that stands for no prompt: there is nothing to ask.
pub(super) const NO_PROMPT: &str = "/";

#[proxy(
    interface = "org.freedesktop.Secret.Service",
    default_service = "org.freedesktop.secrets",
    default_path = "/org/freedesktop/secrets"
)]
pub(super) trait Service {
    /// Gives what was unlocked at once, and the prompt for the rest.
    fn unlock(
        &self,
        objects: &[&ObjectPath<'_>],
    ) -> zbus::Result<(Vec<OwnedObjectPath>, OwnedObjectPath)>;

    /// Gives the keyring, or the prompt that makes it.
    fn create_collection(
        &self,
        properties: HashMap<&str, Variant<'_>>,
        alias: &str,
    ) -> zbus::Result<(OwnedObjectPath, OwnedObjectPath)>;
}

#[proxy(
    interface = "org.freedesktop.Secret.Item",
    default_service = "org.freedesktop.secrets"
)]
pub(super) trait StoredItem {
    fn delete(&self) -> zbus::Result<OwnedObjectPath>;
}

#[proxy(
    interface = "org.freedesktop.Secret.Prompt",
    default_service = "org.freedesktop.secrets"
)]
pub(super) trait Prompt {
    /// Shows the question. The window it belongs to is not known here.
    fn prompt(&self, window_id: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    fn completed(&self, dismissed: bool, result: Variant<'_>) -> zbus::Result<()>;
}
