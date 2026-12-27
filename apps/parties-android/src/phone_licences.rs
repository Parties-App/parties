//! The file with the licences of what others made, which the release build puts
//! into the assets of the package (`host/app/licences.gradle`).

use std::ffi::CStr;
use std::io;
use std::sync::Arc;

use parties_ui::live::ReadLicences;
use parties_ui::live::licences::read_from;
use parties_ui::window::AndroidApp;

/// The file among the assets.
const FILE: &CStr = c"licences.json";

/// How the window reads the file in the package of `app`. `None` for a package
/// that was made without it, as a debug build is.
pub fn of(app: &AndroidApp) -> Option<ReadLicences> {
    let assets = app.asset_manager();
    if assets.open(FILE).is_none() {
        tracing::info!("the package has no licences of others: the window offers none");
        return None;
    }
    Some(Arc::new(move || {
        read_from(assets.open(FILE).ok_or(io::ErrorKind::NotFound)?)
    }))
}
