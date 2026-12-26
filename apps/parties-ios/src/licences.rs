//! The file with the licences of what others made, which `bundle.sh` puts into
//! the bundle when it is given one.

use std::path::Path;
use std::sync::Arc;

use parties_ui::live::ReadLicences;
use parties_ui::live::licences::read_file;

/// The file in the folder of the bundle's resources.
pub const FILE: &str = "licences.json";

/// How the window reads the file in the folder `resources`. `None` for a bundle
/// that was made without it.
#[must_use]
pub fn of(resources: &Path) -> Option<ReadLicences> {
    let file = resources.join(FILE);
    if !file.is_file() {
        tracing::info!("the bundle has no licences of others: the window offers none");
        return None;
    }
    Some(Arc::new(move || read_file(&file)))
}
