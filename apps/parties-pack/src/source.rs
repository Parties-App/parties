//! Where the code of a plugin is.

use std::path::{Path, PathBuf};

use parties_plugin_api::Manifest;
use parties_plugin_api::manifest::Opens;

use crate::Error;

/// The folders of the crates.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) server: PathBuf,
    /// None for a plugin without a page.
    pub(crate) client: Option<PathBuf>,
}

impl Source {
    /// Looks for a crate for each part, and else for one that is both.
    pub(crate) fn find(plugin: &Path, manifest: &Manifest) -> Result<Self, Error> {
        let is_crate = |folder: &Path| folder.join("Cargo.toml").is_file();
        let of_part = |part: &str| {
            let own = plugin.join(part);
            let places = [own.as_path(), plugin];
            let found = places.into_iter().find(|place| is_crate(place));
            found
                .map(Path::to_owned)
                .ok_or_else(|| Error::NoSource(plugin.to_owned()))
        };
        let activity = manifest.face.activity.as_ref();
        let has_page = activity.is_some_and(|activity| activity.opens == Opens::Page);
        Ok(Self {
            server: of_part("server")?,
            client: has_page.then(|| of_part("client")).transpose()?,
        })
    }
}
