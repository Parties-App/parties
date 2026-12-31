//! The pictures kept on disk, on sources made by hand: what the Storage
//! page says of them, what its list offers, where a limit goes, and when
//! "Clear" asks for anything.

use parties_core::{CacheUsage, Kept};

use super::super::lists::{choose, listed};
use super::super::project::project;
use super::super::testing::{NOW, sources};
use super::*;
use crate::model::{ListField, SettingsPage, StorageSettings};

const MIB: u64 = 1024 * 1024;

fn go(view: &mut ViewState, sources: &Sources, command: Command) -> Vec<Effect> {
    route(view, sources, command, NOW)
}

/// A client whose engine keeps so many files and bytes of pictures and of
/// plugins on disk.
fn keeping_both(pictures: (usize, u64), plugins: (usize, u64)) -> Sources {
    let kept = |(files, bytes)| Kept { files, bytes };
    let mut sources = sources(vec![]);
    sources.kept = Some(CacheUsage {
        pictures: kept(pictures),
        plugins: kept(plugins),
        limit: 256 * MIB,
    });
    sources
}

fn keeping(files: usize, bytes: u64) -> Sources {
    keeping_both((files, bytes), (0, 0))
}

fn page(sources: &Sources) -> StorageSettings {
    project(sources, &ViewState::new(true, "Mila"), NOW).storage
}

#[test]
fn the_page_says_what_is_kept() {
    assert_eq!(
        page(&keeping(412, 40_055_603)),
        StorageSettings {
            limit: "256 MB".to_owned(),
            kept: "38.1 MB in 412 pictures".to_owned(),
            total: Some("38.1 MB".to_owned()),
            can_clear: true,
            keeps_files: true,
        }
    );
    // One is one.
    assert_eq!(page(&keeping(1, 2_048)).kept, "2.0 KB in 1 picture");
    // Files of plugins are no pictures, and what there is none of is not
    // named.
    let both = page(&keeping_both((412, 96 * MIB), (9, 23 * MIB)));
    assert_eq!(both.kept, "96.0 MB in 412 pictures, 23.0 MB for plugins");
    assert_eq!(both.total.as_deref(), Some("119.0 MB"));
    let plugins = page(&keeping_both((0, 0), (9, 23 * MIB)));
    assert_eq!(plugins.kept, "23.0 MB for plugins");
    assert!(both.can_clear && plugins.can_clear && !plugins.is_empty());
    // The bytes are added up and not what is said of them, which is rounded
    // down: "96.0" and "23.4" would be "119.4".
    let both = page(&keeping_both(
        (412, 96 * MIB + 72 * 1024),
        (9, 23 * MIB + 481 * 1024),
    ));
    assert_eq!(both.kept, "96.0 MB in 412 pictures, 23.4 MB for plugins");
    assert_eq!(both.total.as_deref(), Some("119.5 MB"));
    // Nothing kept: nothing to clear.
    let empty = page(&keeping(0, 0));
    assert_eq!(
        empty.total.as_deref(),
        Some(StorageSettings::nothing_kept())
    );
    assert_eq!(empty.kept, StorageSettings::nothing_kept());
    assert!(!empty.can_clear && empty.keeps_files && empty.is_empty());
    // An engine without a folder keeps none, and the page says so.
    let none = page(&sources(vec![]));
    assert_eq!(none.kept, StorageSettings::not_kept());
    assert_eq!(none.total, None);
    assert!(!none.can_clear && !none.keeps_files && !none.is_empty());
    // The limit is the row of the database, whatever the engine says.
    let mut sources = keeping(0, 0);
    sources.client.settings.storage.picture_cache_mib = 2048;
    assert_eq!(page(&sources).limit, "2 GB");
}

#[test]
fn a_limit_is_taken_from_the_list_and_written_at_once() {
    let mut sources = keeping(3, 5 * MIB);
    let mut view = ViewState::new(true, "Mila");
    let offered = listed(ListField::StorageLimit, &sources, &view).expect("a list");
    assert_eq!(
        offered.options,
        [
            "64 MB", "128 MB", "256 MB", "512 MB", "1 GB", "2 GB", "4 GB"
        ]
    );
    assert_eq!(offered.current, "256 MB");
    // What the list offers is what the database takes: from the floor of
    // the setting to its ceiling.
    let range = parties_store::settings::PICTURE_CACHE_RANGE_MIB;
    assert_eq!(StorageSettings::LIMITS_MIB[0], *range.start());
    assert_eq!(StorageSettings::LIMITS_MIB[6], *range.end());
    assert!(
        StorageSettings::LIMITS_MIB.contains(&parties_store::settings::defaults::PICTURE_CACHE_MIB)
    );

    assert!(
        go(
            &mut view,
            &sources,
            Command::OpenList(ListField::StorageLimit)
        )
        .is_empty()
    );
    assert_eq!(view.open_list, Some(ListField::StorageLimit));
    let effects = go(&mut view, &sources, Command::ChooseListOption(1));
    let [Effect::SaveSettings(saved)] = &effects[..] else {
        panic!("the settings are saved: {effects:?}");
    };
    assert_eq!(saved.storage.picture_cache_mib, 128);
    assert_eq!(view.open_list, None);
    // The page shows the limit before the database answered.
    write_through(&mut sources, &effects);
    assert_eq!(project(&sources, &view, NOW).storage.limit, "128 MB");
    // The same limit again writes nothing; a place the list does not
    // have chooses nothing.
    view.open_list = Some(ListField::StorageLimit);
    assert!(choose(&mut view, &sources, 1).is_empty());
    view.open_list = Some(ListField::StorageLimit);
    assert!(choose(&mut view, &sources, 7).is_empty());
    // A limit that is on no list (a database written by hand) is shown as
    // it is, and marks nothing.
    sources.client.settings.storage.picture_cache_mib = 300;
    let offered = listed(ListField::StorageLimit, &sources, &view).expect("a list");
    assert_eq!(offered.current, "300 MB");
    assert!(!offered.options.contains(&offered.current));
}

#[test]
fn a_client_that_keeps_nothing_has_no_limit_to_choose_and_nothing_to_clear() {
    let sources = sources(vec![]);
    let mut view = ViewState::new(true, "Mila");
    assert_eq!(listed(ListField::StorageLimit, &sources, &view), None);
    go(
        &mut view,
        &sources,
        Command::OpenList(ListField::StorageLimit),
    );
    assert_eq!(view.open_list, None);
    assert!(go(&mut view, &sources, Command::ClearStorage).is_empty());
}

#[test]
fn clear_asks_the_engine_only_while_something_is_kept() {
    let mut view = ViewState::new(true, "Mila");
    assert_eq!(
        go(&mut view, &keeping(2, 4_096), Command::ClearStorage),
        [Effect::ClearStorage]
    );
    assert_eq!(
        go(
            &mut view,
            &keeping_both((0, 0), (1, 4_096)),
            Command::ClearStorage
        ),
        [Effect::ClearStorage]
    );
    assert!(go(&mut view, &keeping(0, 0), Command::ClearStorage).is_empty());
    // It waits its turn among the writes of the settings: a limit that
    // was set before it is in force when it runs.
    assert!(Effect::ClearStorage.in_order());
    assert!(!Effect::ClearStorage.sets_audio());
}

#[test]
fn what_is_kept_is_in_view_on_the_storage_page_only() {
    let sources = keeping(0, 0);
    let mut view = ViewState::new(true, "Mila");
    assert!(!kept_in_view(&view));
    go(&mut view, &sources, Command::ShowView(View::Settings));
    assert!(!kept_in_view(&view));
    go(
        &mut view,
        &sources,
        Command::ShowSettingsPage(SettingsPage::Storage),
    );
    assert_eq!(view.settings_page, SettingsPage::Storage);
    assert!(kept_in_view(&view));
    go(
        &mut view,
        &sources,
        Command::ShowSettingsPage(SettingsPage::Appearance),
    );
    assert!(!kept_in_view(&view));
    // Nor during the first run, whatever page the view state holds.
    let mut first_run = ViewState::new(false, "");
    first_run.view = View::Settings;
    first_run.settings_page = SettingsPage::Storage;
    assert!(!kept_in_view(&first_run));
}
