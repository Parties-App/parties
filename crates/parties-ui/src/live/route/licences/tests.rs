//! When the file is read, and when it is not.

use std::sync::Arc;

use super::super::super::effect::{Effect, Outcome};
use super::super::super::licences::LicencesError;
use super::super::super::testing::{NOW, one_party};
use super::super::super::view::ViewState;
use super::super::{route, settle};
use crate::commands::Command;
use crate::fixtures::app::licences::book;
use crate::model::Licences;

fn view(licences: Option<Licences>) -> ViewState {
    let mut view = ViewState::new(true, "Mila");
    view.licences = licences;
    view
}

/// Presses the row and says whether the file is read for it.
fn opens(view: &mut ViewState) -> bool {
    match &route(view, &one_party(), Command::ReadLicences, NOW)[..] {
        [] => false,
        [Effect::ReadLicences] => true,
        other => panic!("{other:?}"),
    }
}

fn ends(view: &mut ViewState, read: Result<(), LicencesError>) {
    let outcome = Outcome::LicencesRead(read.map(|()| Arc::new(book())));
    let next = settle(view, &one_party(), outcome, NOW);
    assert!(next.is_empty(), "{next:?}");
}

#[test]
fn the_file_is_read_once_and_stays_read() {
    let mut view = view(Some(Licences::Unread));
    assert!(opens(&mut view));
    assert_eq!(view.licences, Some(Licences::Reading));
    assert!(!opens(&mut view), "it is on its way");
    ends(&mut view, Ok(()));
    let read = view.licences.clone();
    assert_eq!(read, Some(Licences::Read(Arc::new(book()))));
    assert!(!opens(&mut view));
    assert_eq!(view.licences, read);
}

#[test]
fn a_file_that_failed_is_tried_again() {
    let mut view = view(Some(Licences::Unread));
    assert!(opens(&mut view));
    ends(&mut view, Err(LicencesError::NotJson));
    assert_eq!(view.licences, Some(Licences::Failed));
    assert!(opens(&mut view));
    assert_eq!(view.licences, Some(Licences::Reading));
    ends(&mut view, Ok(()));
    assert!(matches!(view.licences, Some(Licences::Read(_))));
}

#[test]
fn a_host_without_the_file_is_asked_for_nothing() {
    let mut view = view(None);
    assert!(!opens(&mut view));
    ends(&mut view, Ok(()));
    assert_eq!(view.licences, None);
}

/// The page would say for ever that the licences are on their way.
#[test]
fn a_reading_that_was_not_taken_on_can_be_tried_again() {
    let mut view = view(Some(Licences::Unread));
    let effects = route(&mut view, &one_party(), Command::ReadLicences, NOW);
    view.not_asked(&effects);
    assert_eq!(view.licences, Some(Licences::Failed));
}
