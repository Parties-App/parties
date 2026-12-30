//! A secret on its way through this program, and where it comes from.

use core::fmt;
use std::path::PathBuf;

use parties_identity::Zeroizing;

/// A secret text: a join password, a secret setting of a plugin. Wiped when dropped; `Debug` prints
/// nothing of it.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    /// Wraps a secret.
    #[must_use]
    pub fn new(text: String) -> Self {
        Self(Zeroizing::new(text))
    }

    /// The secret itself.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Takes the secret out, still wiped when dropped.
    #[must_use]
    pub fn into_inner(self) -> Zeroizing<String> {
        self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// Where a secret comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source<T> {
    /// An argument or an environment variable carried it.
    Given(T),
    /// The first line of standard input.
    Stdin,
    /// A file.
    File(PathBuf),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_do_not_print() {
        let secret = Secret::new("hunter2".to_owned());
        assert_eq!(format!("{secret:?}"), "Secret(..)");
        let source = Source::Given(secret);
        assert!(!format!("{source:?}").contains("hunter2"));
    }
}
