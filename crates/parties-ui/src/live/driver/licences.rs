//! The file with the licences, which the host hands over.

use std::sync::Arc;

use super::super::effect::Outcome;
use super::super::licences::{self, LicencesError};
use super::Shared;

impl Shared {
    /// Reads the licences on the blocking pool: the host may wait for a disk,
    /// and the file is long. `None` in a host that has none.
    pub(super) async fn read_licences(&self) -> Option<Outcome> {
        let read = self.options.licences.clone()?;
        let book = tokio::task::spawn_blocking(move || licences::read(&read)).await;
        // A host that panicked handed over nothing.
        let book = book.unwrap_or(Err(LicencesError::NotRead));
        Some(Outcome::LicencesRead(book.map(Arc::new)))
    }
}
