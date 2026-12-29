//! What `parties-fuzz` needs of the inside of this crate.

use crate::archive::Writer;
use crate::component;
use crate::manifest::Capabilities;
use crate::package::PackageError;
use crate::place::{self, Place};
use crate::texts::Named;
use crate::{ApiVersion, Manifest};

/// Checks one file of a package by the rules of its place.
///
/// # Errors
///
/// What [`Package::read`](crate::Package::read) says of such a file.
pub fn check_file(name: &str, contents: &[u8]) -> Result<(), PackageError> {
    let place = Place::of(name).ok_or_else(|| PackageError::Place(name.to_owned()))?;
    let component = |file| move |error| PackageError::Component { file, error };
    match place {
        Place::Manifest => {
            let source = String::from_utf8_lossy(contents);
            Manifest::parse(&source)
                .map(drop)
                .map_err(PackageError::Manifest)
        }
        Place::Server => {
            let capabilities = Capabilities::default();
            component::check_server(contents, ApiVersion::CURRENT, &capabilities)
                .map_err(component(place::SERVER))
        }
        Place::Client => {
            component::check_client(contents, ApiVersion::CURRENT).map_err(component(place::CLIENT))
        }
        _ => {
            let named = Named::new("name", ["name", "summary"]);
            place::check(place, name, contents, &named)
        }
    }
}

/// An archive of these files, whatever they are, each compressed if that
/// makes it smaller.
#[must_use]
pub fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = Writer::default();
    for (name, contents) in files {
        if writer.compress(name, contents).is_err() {
            writer.store(name, contents);
        }
    }
    writer.finish()
}
