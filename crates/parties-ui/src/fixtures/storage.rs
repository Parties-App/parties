//! What the Storage page says is kept.

use crate::{model::StorageSettings, msg};

/// What there may be: both kinds of files, one of them, none, and a client that
/// has no place for any.
pub const STORAGE_STATES: [&str; 5] = ["both", "pictures", "plugins", "nothing", "no-place"];

const PICTURES: &str = "96.0 MB";
const PLUGINS: &str = "23.4 MB";
const TOGETHER: &str = "119.4 MB";

/// The page of a client that has both, in the state it is first in.
pub(super) fn glass() -> StorageSettings {
    let both = msg::storage_both_kept(&pictures(), &plugins());
    page(both, TOGETHER)
}

/// "Clear" was pressed.
pub(super) fn clear(storage: &mut StorageSettings) {
    let limit = std::mem::take(&mut storage.limit);
    *storage = StorageSettings { limit, ..nothing() };
}

fn pictures() -> String {
    msg::storage_pictures_kept(412, PICTURES)
}

fn plugins() -> String {
    msg::storage_plugins_kept(PLUGINS)
}

fn page(kept: String, total: &str) -> StorageSettings {
    StorageSettings {
        limit: StorageSettings::limit_label(256),
        kept,
        total: Some(total.to_owned()),
        can_clear: true,
        keeps_files: true,
    }
}

fn nothing() -> StorageSettings {
    let nothing = StorageSettings::nothing_kept();
    StorageSettings {
        can_clear: false,
        ..page(nothing.to_owned(), nothing)
    }
}

/// The page in the state of this name.
pub fn glass_storage(state: &str) -> Option<StorageSettings> {
    Some(match state {
        "both" => glass(),
        "pictures" => page(pictures(), PICTURES),
        "plugins" => page(plugins(), PLUGINS),
        "nothing" => nothing(),
        "no-place" => StorageSettings {
            kept: StorageSettings::not_kept().to_owned(),
            total: None,
            keeps_files: false,
            ..nothing()
        },
        _ => return None,
    })
}
