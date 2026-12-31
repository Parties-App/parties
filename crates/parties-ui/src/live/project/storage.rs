//! The Storage page: the limit the database keeps, and what the engine says it
//! keeps on this device right now.

use parties_core::CacheUsage;
use parties_store::settings as stored;

use super::text;
use crate::model::StorageSettings;
use crate::msg;

pub(super) fn storage_settings(
    storage: &stored::StorageSettings,
    kept: Option<CacheUsage>,
) -> StorageSettings {
    StorageSettings {
        limit: StorageSettings::limit_label(storage.picture_cache_mib),
        kept: kept.map_or_else(
            || StorageSettings::not_kept().to_owned(),
            |kept| said(&kept),
        ),
        total: kept.map(|kept| {
            if kept.files() > 0 {
                text::size(kept.bytes())
            } else {
                StorageSettings::nothing_kept().to_owned()
            }
        }),
        can_clear: kept.is_some_and(|kept| kept.files() > 0),
        keeps_files: kept.is_some(),
    }
}

/// What is kept, in a line. What there is nothing of is not in it.
fn said(kept: &CacheUsage) -> String {
    let (pictures, plugins) = (kept.pictures, kept.plugins);
    let pictures = (pictures.files > 0)
        .then(|| msg::storage_pictures_kept(pictures.files, &text::size(pictures.bytes)));
    let plugins =
        (plugins.files > 0).then(|| msg::storage_plugins_kept(&text::size(plugins.bytes)));
    match (pictures, plugins) {
        (Some(pictures), Some(plugins)) => msg::storage_both_kept(&pictures, &plugins),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => StorageSettings::nothing_kept().to_owned(),
    }
}
