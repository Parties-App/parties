//! What the Storage page says is kept.

use crate::{model::StorageSettings, msg};

/// What there may be: both kinds of files, one of them, none, and a client that
/// has no place for any.
pub const STORAGE_STATES: [&str; 5] = ["both", "pictures", "plugins", "nothing", "no-place"];

/// The page of a client that has both, in the state it is first in.
pub(super) fn glass() -> StorageSettings {
    page(both(), true)
}

fn pictures() -> String {
    msg::storage_pictures_kept(412, "96.0 MB")
}

fn plugins() -> String {
    msg::storage_plugins_kept("23.4 MB")
}

fn both() -> String {
    msg::storage_both_kept(&pictures(), &plugins())
}

fn page(kept: String, keeps_files: bool) -> StorageSettings {
    StorageSettings {
        limit: StorageSettings::limit_label(256),
        can_clear: keeps_files && kept != StorageSettings::nothing_kept(),
        kept,
        keeps_files,
    }
}

/// The page in the state of this name.
pub fn glass_storage(state: &str) -> Option<StorageSettings> {
    Some(match state {
        "both" => glass(),
        "pictures" => page(pictures(), true),
        "plugins" => page(plugins(), true),
        "nothing" => page(StorageSettings::nothing_kept().to_owned(), true),
        "no-place" => page(StorageSettings::not_kept().to_owned(), false),
        _ => return None,
    })
}
