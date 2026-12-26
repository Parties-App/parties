//! The licences of what others made, for the views that show them: a file
//! with an entry of every kind and six hundred in all, and how far one is
//! that was not read.

use std::sync::Arc;

use parties_ui::{
    ShellModel,
    fixtures::{self, Pictures, app::licences},
    model::{Licences, ShellState},
};

use super::views::View;

/// So many entries as a real file has.
const ENTRIES: usize = 600;

/// Somebody whose application brings the file along, and has read it.
pub fn read(pictures: &Pictures) -> ShellState {
    let mut state = licences::brought(fixtures::glass_home(pictures));
    let mut book = licences::book();
    let others = licences::many(ENTRIES - book.parts.len());
    book.parts.extend(others.parts);
    state.app.licences = Some(Licences::Read(Arc::new(book)));
    state
}

/// Puts the file where `view` has it, once the page is there: opening that
/// has it read.
pub fn open(model: &ShellModel, view: View) {
    let licences = match view {
        View::LicencesWaiting => Licences::Reading,
        View::LicencesFailed => Licences::Failed,
        _ => return,
    };
    let mut state = model.snapshot();
    state.app.licences = Some(licences);
    model.apply(state);
}
