//! A session with the Secret Service, and what the keystore does in it.
//!
//! Read in the source of `secret-service` 5.2.0:
//!
//! - **The session** is asked for by its algorithm, and this one is always
//!   encrypted ([`EncryptionType::Dh`]): the bus never carries a secret in
//!   the clear. A service without it is an error.
//! - **An item** has two attributes, `service` and `username`, which is the
//!   name of the entry, and a label made of the two. Attributes are not
//!   encrypted, and those names are not secret. An entry is found by them in
//!   every keyring, and a new one goes to the default one.
//! - **A question to the user** is a prompt: an object of the service that
//!   says with a signal how it ended ([`question`]). A service that ends says
//!   nothing, so the owner of its name is watched while one is open.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::StreamExt as _;
use secret_service::{Collection, EncryptionType, Error, Item, SecretService};
use zbus::connection;
use zbus::fdo::{DBusProxy, NameOwnerChangedStream};
use zbus::names::{BusName, OwnedUniqueName, WellKnownName};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, Value};
use zeroize::Zeroizing;

use super::question::{self, PromptProxy, ServiceProxy, StoredItemProxy};
use super::{Failure, Request, What, ending, has_ended, is_ending, is_unknown};
use crate::keystore::KeystoreError;

/// The name of the Secret Service on the bus.
const SECRETS: WellKnownName<'static> =
    WellKnownName::from_static_str_unchecked("org.freedesktop.secrets");

/// What a service calls a session it does not know.
const NO_SESSION: &str = "org.freedesktop.Secret.Error.NoSession";

/// How long the service has for one call. A question to the user is none:
/// the call that shows it answers at once.
const CALL_LIMIT: Duration = Duration::from_secs(30);

/// The name of the keyring that is made where a desktop has none.
const DEFAULT_KEYRING: &str = "Default keyring";

/// A session with the service, over a connection of its own, which closes
/// when this is dropped.
pub(super) struct Session {
    secrets: SecretService<'static>,
    /// The same service, for the calls that may ask the user.
    asking: ServiceProxy<'static>,
    bus: DBusProxy<'static>,
    /// The connection that has the name of the service.
    owner: OwnedUniqueName,
    /// The `service` of the entries.
    service: String,
}

/// Why something was not done in a session.
enum Trouble {
    /// What the library or the bus reported. Whether another try may help is
    /// still to be found out.
    Keyring(Error),
    /// Another try would end the same way, or ask the user again.
    Final(KeystoreError),
}

/// What the user is asked for.
#[derive(Clone, Copy)]
enum Question {
    /// To unlock a keyring, or to make one. An answer that comes when nobody
    /// waits any more does that and nothing for the call.
    Access,
    /// Whether an item is to be removed. A later yes removes it still.
    Removal,
}

impl Question {
    /// The client ended before the answer.
    fn left_open(self) -> KeystoreError {
        match self {
            Self::Access => is_ending(),
            Self::Removal => is_unknown(),
        }
    }

    /// The keyring ended before it said what the answer was.
    fn unanswered(self) -> KeystoreError {
        match self {
            Self::Access => convert(&Error::PromptDisconnected),
            Self::Removal => KeystoreError::Platform(
                "the keyring ended before it said whether the item was removed".to_owned(),
            ),
        }
    }
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        Self::Keyring(error)
    }
}

impl From<zbus::Error> for Trouble {
    fn from(error: zbus::Error) -> Self {
        Self::Keyring(error.into())
    }
}

impl Session {
    /// Opens a session; the bus starts the service if it does not run.
    ///
    /// # Errors
    ///
    /// Why there is none.
    pub(super) async fn open(service: &str) -> Result<Self, String> {
        let connection = async {
            connection::Builder::session()?
                .method_timeout(CALL_LIMIT)
                .build()
                .await
        }
        .await
        .map_err(|error| format!("no session bus: {error}"))?;
        let secrets = SecretService::connect_with_existing(EncryptionType::Dh, connection.clone())
            .await
            .map_err(|error| error.to_string())?;
        let asking = ServiceProxy::builder(&connection)
            .cache_properties(CacheProperties::No)
            .build()
            .await
            .map_err(|error| error.to_string())?;
        let bus = DBusProxy::new(&connection)
            .await
            .map_err(|error| error.to_string())?;
        let owner = bus
            .get_name_owner(BusName::from(SECRETS))
            .await
            .map_err(|error| error.to_string())?;
        Ok(Self {
            secrets,
            asking,
            bus,
            owner,
            service: service.to_owned(),
        })
    }

    /// Does what `request` asks for.
    pub(super) async fn answer(
        &self,
        request: &Request,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, Failure> {
        match self.act(request).await {
            Ok(found) => Ok(found),
            Err(Trouble::Final(error)) => Err(Failure::Final(error)),
            Err(Trouble::Keyring(error)) => {
                let says = convert(&error);
                let answered = matches!(says, KeystoreError::NoAccess(_));
                if !answered && (is_no_session(&error) || self.is_over().await) {
                    Err(Failure::Gone(says))
                } else {
                    Err(Failure::Final(says))
                }
            }
        }
    }

    async fn act(&self, request: &Request) -> Result<Option<Zeroizing<Vec<u8>>>, Trouble> {
        let items = self.items(&request.entry).await?;
        match (&request.what, items.as_slice()) {
            (What::Put(text), []) => self.create(&request.entry, text).await?,
            (What::Put(text), [item]) => item.set_secret(text.as_bytes(), "text/plain").await?,
            (What::Get, []) => {}
            (What::Get, [item]) => return Ok(Some(Zeroizing::new(item.get_secret().await?))),
            (What::Put(_) | What::Get, several) => {
                return Err(Trouble::Final(KeystoreError::Platform(format!(
                    "{} items have the name of the entry",
                    several.len()
                ))));
            }
            (What::Remove, items) => {
                for item in items {
                    self.delete(&item.item_path).await?;
                }
            }
        }
        Ok(None)
    }

    /// The attributes an entry is found by.
    fn attributes<'a>(&'a self, entry: &'a str) -> HashMap<&'a str, &'a str> {
        HashMap::from([("service", self.service.as_str()), ("username", entry)])
    }

    /// The items of an entry, unlocked. There is one or none, unless another
    /// program made more.
    async fn items(&self, entry: &str) -> Result<Vec<Item<'_>>, Trouble> {
        let found = self.secrets.search_items(self.attributes(entry)).await?;
        if !found.locked.is_empty() {
            let locked: Vec<&ObjectPath<'_>> =
                found.locked.iter().map(|item| &*item.item_path).collect();
            self.unlock(&locked).await?;
        }
        Ok(found.unlocked.into_iter().chain(found.locked).collect())
    }

    /// Makes the item of an entry that has none, in the default keyring.
    async fn create(&self, entry: &str, text: &str) -> Result<(), Trouble> {
        let keyring = self.default_keyring().await?;
        let label = format!("{} ({entry})", self.service);
        let made = keyring.create_item(
            &label,
            self.attributes(entry),
            text.as_bytes(),
            true,
            "text/plain",
        );
        // The crate may wait for the user in there, and would do so after
        // the service is gone.
        let mut owners = self.owner_changes().await?;
        tokio::select! {
            biased;
            made = made => made.map(drop).map_err(Trouble::from),
            _ = owners.next() => Err(Error::Unavailable.into()),
        }
    }

    async fn delete(&self, item: &OwnedObjectPath) -> Result<(), Trouble> {
        let item = StoredItemProxy::builder(self.bus.inner().connection())
            .path(item)?
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        let prompt = item.delete().await?;
        self.ask_the_user(&prompt, Question::Removal).await
    }

    async fn unlock(&self, objects: &[&ObjectPath<'_>]) -> Result<(), Trouble> {
        let (_unlocked, prompt) = self.asking.unlock(objects).await?;
        self.ask_the_user(&prompt, Question::Access).await
    }

    /// The default keyring, unlocked. It is there from the first sign-in
    /// with a password; a user who is signed in without one starts with
    /// none, and is asked here for the password it is to have.
    async fn default_keyring(&self) -> Result<Collection<'_>, Trouble> {
        let keyring = match self.secrets.get_default_collection().await {
            Err(Error::NoResult) => {
                let label =
                    HashMap::from([(question::KEYRING_LABEL, Value::from(DEFAULT_KEYRING))]);
                let (_made, prompt) = self.asking.create_collection(label, "default").await?;
                self.ask_the_user(&prompt, Question::Access).await?;
                self.secrets.get_default_collection().await?
            }
            found => found?,
        };
        if keyring.is_locked().await? {
            self.unlock(&[&*keyring.collection_path]).await?;
        }
        Ok(keyring)
    }

    /// Shows the question a call gave, if it gave one, and waits: until it is
    /// answered, the service ends or the client does. None of the three is a
    /// reason to ask again. Once the client is ending nothing is shown.
    ///
    /// What is on the screen then stays there, and what it was `about` says
    /// what that means for the call. The interface has `Dismiss` to take a question
    /// back, but it brings GNOME Keyring 46 down, for every program of the
    /// user (seen: an assertion in its `gkd-secret-unlock.c`).
    async fn ask_the_user(&self, prompt: &OwnedObjectPath, about: Question) -> Result<(), Trouble> {
        if prompt.as_str() == question::NO_PROMPT {
            return Ok(());
        }
        if has_ended() {
            return Err(Trouble::Final(is_ending()));
        }
        let ended = || Trouble::Final(about.unanswered());
        let question = PromptProxy::builder(self.bus.inner().connection())
            .path(prompt)?
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        let mut answers = question.receive_completed().await?;
        let mut owners = self.owner_changes().await?;
        if let Err(error) = question.prompt("").await {
            // If it ended before it said so, the question may have been there.
            return Err(if self.is_over().await {
                ended()
            } else {
                error.into()
            });
        }
        let answer = tokio::select! {
            biased;
            answer = answers.next() => answer.ok_or_else(ended)?,
            _ = owners.next() => return Err(ended()),
            () = ending() => return Err(Trouble::Final(about.left_open())),
        };
        if answer.args()?.dismissed {
            return Err(Error::Prompt.into());
        }
        Ok(())
    }

    /// Yields something when the name of the service changes hands. That it
    /// did so before is an error.
    async fn owner_changes(&self) -> Result<NameOwnerChangedStream, Trouble> {
        let changes = self
            .bus
            .receive_name_owner_changed_with_args(&[(0, SECRETS.as_str())])
            .await?;
        if self.is_over().await {
            return Err(Error::Unavailable.into());
        }
        Ok(changes)
    }

    /// Whether the service this session is with is gone, or the bus.
    async fn is_over(&self) -> bool {
        self.bus
            .get_name_owner(BusName::from(SECRETS))
            .await
            .map_or(true, |owner| owner != self.owner)
    }
}

/// Whether the service does not know the session it was asked in.
fn is_no_session(error: &Error) -> bool {
    matches!(error, Error::Zbus(zbus::Error::MethodError(name, _, _)) if name.as_str() == NO_SESSION)
}

/// An error of the library as one of this crate, in words for whoever has to
/// answer the keyring. None of its errors carries what an item holds.
fn convert(error: &Error) -> KeystoreError {
    let words = match error {
        Error::Locked => "the keyring is locked",
        Error::Prompt => "the question of the keyring was dismissed",
        Error::PromptDisconnected => "the keyring ended before its question was answered",
        Error::NoResult => "there is no default keyring",
        _ => return KeystoreError::Platform(error.to_string()),
    };
    KeystoreError::NoAccess(words.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_of_the_keyring_is_said_in_plain_words() {
        for (error, words) in [
            (Error::Locked, "the keyring is locked"),
            (Error::Prompt, "the question of the keyring was dismissed"),
            (Error::NoResult, "there is no default keyring"),
            (
                Error::PromptDisconnected,
                "the keyring ended before its question was answered",
            ),
        ] {
            assert_eq!(convert(&error), KeystoreError::NoAccess(words.to_owned()));
        }
        assert_eq!(
            convert(&Error::Crypto("no key")),
            KeystoreError::Platform("Crypto error: no key".to_owned())
        );
    }
}
