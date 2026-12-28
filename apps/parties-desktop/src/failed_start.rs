//! What the user is told when the client could not start: what happened and
//! what to do, in plain words. The error itself is for the log and the error
//! output: it names paths and what the system said, and is in English.

use std::error::Error;
use std::iter::successors;

use parties_store::{KeystoreError, StoreError};

use crate::l10n::msg;
use crate::services::Notification;

/// The notification of a start that ended with `error`.
#[must_use]
pub fn notification(error: &(dyn Error + 'static)) -> Notification {
    // The causes are looked through as well: the database reports what the
    // keystore did, and the window what the database did.
    let text = successors(Some(error), |&error| error.source())
        .find_map(known)
        .unwrap_or_else(msg::start_failed);
    Notification {
        title: msg::start_failed_title().to_owned(),
        body: text.to_owned(),
    }
}

/// The text for an error the user can do something of their own about.
fn known(error: &(dyn Error + 'static)) -> Option<&'static str> {
    match error.downcast_ref::<KeystoreError>() {
        Some(KeystoreError::NoService(_)) => return Some(msg::start_no_keyring()),
        Some(KeystoreError::NoAccess(_)) => return Some(msg::start_keyring_closed()),
        _ => {}
    }
    match error.downcast_ref::<StoreError>() {
        Some(StoreError::NewerSchema { .. }) => Some(msg::start_data_newer()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use parties_ui::live::LiveError;

    use super::*;
    use crate::shell::StartError;

    #[test]
    fn a_start_that_failed_says_what_to_do_and_no_detail() {
        const DETAIL: &str = "/home/one/secret";
        let no_access = || KeystoreError::NoAccess(DETAIL.to_owned());
        let newer = || StoreError::NewerSchema {
            found: 9,
            supported: 8,
        };
        let cases: [(Box<dyn Error>, &str); 7] = [
            (
                StartError::Keystore(KeystoreError::NoService(DETAIL.to_owned())).into(),
                msg::start_no_keyring(),
            ),
            (
                StartError::Keystore(no_access()).into(),
                msg::start_keyring_closed(),
            ),
            // The key is first read deeper down.
            (
                StartError::Live(LiveError::Store(StoreError::Keystore(no_access()))).into(),
                msg::start_keyring_closed(),
            ),
            (StartError::Store(newer()).into(), msg::start_data_newer()),
            (
                StartError::Keystore(KeystoreError::Platform(DETAIL.to_owned())).into(),
                msg::start_failed(),
            ),
            (
                StartError::DataDir(std::io::Error::other(DETAIL)).into(),
                msg::start_failed(),
            ),
            (DETAIL.into(), msg::start_failed()),
        ];
        for (error, text) in cases {
            let told = notification(&*error);
            assert_eq!(told.title, "Parties could not start");
            assert_eq!(told.body, text, "{error}");
            assert!(!told.body.contains(DETAIL));
        }
    }
}
