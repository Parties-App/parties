//! The licences of what others made: when their file is read, and what came
//! of it.

use std::sync::Arc;

use super::super::effect::Effect;
use super::super::licences::LicencesError;
use super::super::view::ViewState;
use crate::model::{LicenceBook, Licences};

/// Has the file read, in a client that has one, unless it was read or is on
/// its way. One that failed is tried again.
pub(super) fn read(view: &mut ViewState) -> Vec<Effect> {
    match &mut view.licences {
        Some(licences @ (Licences::Unread | Licences::Failed)) => {
            *licences = Licences::Reading;
            vec![Effect::ReadLicences]
        }
        Some(Licences::Reading | Licences::Read(_)) | None => Vec::new(),
    }
}

/// Shows what was `read`.
pub(super) fn show(view: &mut ViewState, read: Result<Arc<LicenceBook>, LicencesError>) {
    if let Some(licences) = &mut view.licences {
        *licences = read.map_or(Licences::Failed, Licences::Read);
    }
}

#[cfg(test)]
mod tests;
