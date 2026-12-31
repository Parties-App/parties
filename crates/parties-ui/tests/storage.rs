//! Headless tests of the Storage page of Settings, on the fixture: the
//! card of what is kept, its list of limits, "Clear", and that the
//! page fits the window at both sizes that matter.

mod common;

use common::Harness;
use lurq::layout::quad::QuadContent;
use parties_ui::ShellModel;
use parties_ui::fixtures::{self, Pictures};
use parties_ui::model::{ListField, SettingsPage, StorageSettings};
use parties_ui::theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH};

const SIZES: [(u32, u32); 2] = [
    (common::WIDTH, common::HEIGHT),
    (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT),
];

/// The texts the tree paints, with the box of each and whether all of its
/// width shows.
fn painted_texts(shell: &Harness) -> Vec<(String, bool)> {
    shell
        .tree
        .painted_quads()
        .into_iter()
        .filter_map(|quad| {
            let QuadContent::Text { text, .. } = &quad.content else {
                return None;
            };
            let clip = &quad.clip;
            let whole = !clip.active
                || (quad.x >= clip.x - 0.01 && quad.x + quad.width <= clip.x + clip.width + 0.01);
            Some((text.clone(), whole))
        })
        .collect()
}

#[test]
fn the_storage_page_is_the_last_page_of_the_app_group() {
    let mut shell = Harness::settings(SettingsPage::Appearance);
    assert_eq!(SettingsPage::ALL.last(), Some(&SettingsPage::Storage));
    assert_eq!(SettingsPage::Storage.label(), "Storage");
    // Its row of the navigation stands under Appearance, and above the
    // voice block, in the smallest window too.
    shell.tree.resize(WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
    shell.pass();
    let (appearance, storage) = (
        shell.bounds("settings-appearance"),
        shell.bounds("settings-storage"),
    );
    assert_eq!(storage.1, appearance.1 + appearance.3 + 2.0);
    let voice = shell.bounds("voice-block");
    assert!(
        storage.1 + storage.3 <= voice.1,
        "{storage:?} over {voice:?}"
    );

    shell.click("settings-storage");
    assert_eq!(shell.model.snapshot().settings_page, SettingsPage::Storage);
    assert!(shell.has_class("settings-storage", "current"));
    assert_eq!(shell.text("settings-title"), "Storage");
}

#[test]
fn the_card_says_what_is_kept_and_what_keeping_means() {
    for size in SIZES {
        let mut shell = Harness::settings(SettingsPage::Storage);
        shell.tree.resize(size.0, size.1);
        shell.pass();
        let what = format!("{size:?}");

        // The page fits the window: nothing scrolls.
        let page = shell.bounds("settings-page");
        assert!(page.1 + page.3 <= size.1 as f32, "{what}: {page:?}");
        // One card: two settings and a line under them. In the smallest
        // window the line under "Keep up to" has a second one.
        let card = shell.bounds("settings-kept-files");
        let wraps = size.0 == WINDOW_MIN_WIDTH;
        assert_eq!(card.3, if wraps { 292.0 } else { 284.0 }, "{what}");
        let limit = shell.bounds("storage-limit");
        let clear = shell.bounds("storage-clear");
        assert_eq!((limit.2, limit.3), (148.0, 44.0), "{what}");
        assert_eq!(clear.3, 34.0, "{what}");
        // Both controls end where the card's padding begins.
        let inner_end = card.0 + card.2 - 28.0;
        assert_eq!(limit.0 + limit.2, inner_end, "{what}");
        assert!((clear.0 + clear.2 - inner_end).abs() < 0.01, "{what}");
        assert!(clear.1 > limit.1 + limit.3, "{what}");

        // Every word of the card, and none of it cut off.
        let texts = painted_texts(&shell);
        for copy in [
            "Storage",
            "What Parties keeps on this computer, and how much room it may take.",
            "Pictures and plugins",
            "Pictures you have seen and the plugins of your parties, kept so they show at once next time.",
            "Keep up to",
            "When full, what you have not used for the longest goes first. Plugins take half of it at most.",
            "256 MB",
            "In use",
            "96.0 MB in 412 pictures, 23.4 MB for plugins",
            "Clear",
            "Encrypted with a key each party gives when you enter. Without the party they cannot be read.",
        ] {
            assert!(
                texts.iter().any(|(text, whole)| text == copy && *whole),
                "{what}: {copy:?} is shown whole"
            );
        }
    }
}

#[test]
fn the_limit_is_chosen_from_its_list() {
    let mut shell = Harness::settings(SettingsPage::Storage);
    shell.click("storage-limit");
    let list = shell.model.snapshot().open_list.expect("the list is open");
    assert_eq!(list.field, ListField::StorageLimit);
    assert_eq!(list.options.len(), StorageSettings::LIMITS_MIB.len());
    assert_eq!(shell.text("list-option-0-label"), "64 MB");
    assert_eq!(shell.text("list-option-6-label"), "4 GB");
    assert!(shell.has_class("list-option-2", "selected"));
    // The list hangs under its field and is as wide.
    let (field, popup) = (shell.bounds("storage-limit"), shell.bounds("list-popup"));
    assert_eq!((popup.0, popup.2), (field.0, field.2));
    assert_eq!(popup.1, field.1 + field.3 + 4.0);

    shell.click("list-option-4");
    let state = shell.model.snapshot();
    assert_eq!(state.open_list, None);
    assert_eq!(state.storage.limit, "1 GB");
    shell.click("storage-limit");
    assert!(shell.has_class("list-option-4", "selected"));
}

#[test]
fn clear_empties_the_cache_and_then_has_nothing_to_do() {
    let mut shell = Harness::settings(SettingsPage::Storage);
    assert!(!shell.has_class("storage-clear", "inert"));
    shell.click("storage-clear");
    let storage = shell.model.snapshot().storage;
    assert_eq!(storage.kept, StorageSettings::nothing_kept());
    assert!(!storage.can_clear);
    assert!(
        painted_texts(&shell)
            .iter()
            .any(|(text, _)| text == "Nothing kept right now")
    );
    // The button is dimmed and deaf; the limit is still to be chosen.
    assert!(shell.has_class("storage-clear", "inert"));
    shell.click("storage-clear");
    assert_eq!(shell.model.snapshot().storage, storage);
    assert!(!shell.has_class("storage-limit", "inert"));
}

/// What the line under "In use" says in each state, whether there is something
/// to clear, and whether a limit is to be chosen.
const STATES: [(&str, &str, bool, bool); 5] = [
    (
        "both",
        "96.0 MB in 412 pictures, 23.4 MB for plugins",
        true,
        true,
    ),
    ("pictures", "96.0 MB in 412 pictures", true, true),
    ("plugins", "23.4 MB for plugins", true, true),
    ("nothing", "Nothing kept right now", false, true),
    ("no-place", "Nothing is kept on this computer", false, false),
];

fn in_state(name: &str, size: (u32, u32)) -> Harness {
    let mut state = fixtures::glass_settings(&Pictures::none(), SettingsPage::Storage);
    // A shortcut that is being recorded takes every key.
    state.hotkeys.capturing = None;
    state.storage = fixtures::glass_storage(name).expect("a state");
    Harness::on_model_in(ShellModel::new(state), false, size)
}

#[test]
fn the_card_says_what_there_is_and_offers_what_it_can_do() {
    assert_eq!(STATES.map(|state| state.0), fixtures::STORAGE_STATES);
    for size in SIZES {
        for (name, says, clears, chooses) in STATES {
            let mut shell = in_state(name, size);
            let texts = painted_texts(&shell);
            assert!(
                texts.iter().any(|(text, whole)| text == says && *whole),
                "{name} at {size:?}: {texts:?}"
            );
            assert_eq!(shell.has_class("storage-clear", "inert"), !clears, "{name}");
            assert_eq!(
                shell.has_class("storage-limit", "inert"),
                !chooses,
                "{name}"
            );
            // The keyboard stops at what works and at nothing else.
            let mut stops = Vec::new();
            for _ in 0..40 {
                shell.key("Tab");
                stops.extend(shell.focused());
            }
            let stops_at = |id: &str| stops.iter().any(|stop| stop == id);
            assert_eq!(stops_at("storage-clear"), clears, "{name}: {stops:?}");
            assert_eq!(stops_at("storage-limit"), chooses, "{name}: {stops:?}");
        }
    }
    let mut shell = in_state("no-place", SIZES[0]);
    shell.click("storage-limit");
    assert_eq!(shell.model.snapshot().open_list, None);
    let before = shell.model.snapshot();
    shell.click("storage-clear");
    assert_eq!(shell.model.snapshot(), before);
}

#[test]
fn clear_by_the_keyboard_leaves_it_on_the_list() {
    let mut shell = in_state("plugins", SIZES[1]);
    let list = |shell: &mut Harness| shell.focused().as_deref() == Some("storage-limit");
    for _ in 0..40 {
        if !list(&mut shell) {
            shell.key("Tab");
        }
    }
    shell.key("Tab");
    assert_eq!(shell.focused().as_deref(), Some("storage-clear"));
    shell.key("Enter");
    shell.pass();
    let storage = shell.model.snapshot().storage;
    assert_eq!(storage.kept, StorageSettings::nothing_kept());
    assert!(list(&mut shell), "{:?}", shell.focused());
    assert!(shell.ringed());
    // The list works from there.
    shell.key("Enter");
    assert!(shell.model.snapshot().open_list.is_some());

    // The mouse gives the focus to nothing.
    let mut shell = in_state("plugins", SIZES[1]);
    shell.click("storage-clear");
    assert_eq!(shell.focused(), None);
}

/// The toolkit keeps what is said for its tools alone.
#[cfg(feature = "mcp")]
#[test]
fn the_card_is_called_what_it_is_and_says_when_nothing_is_kept() {
    let says = |shell: &mut Harness, id: &str, what: &str| {
        let element = shell.tree.get_element_by_id_mut(id).expect("an element");
        element.description(what)
    };
    let mut shell = in_state("both", SIZES[0]);
    assert_eq!(
        says(&mut shell, "storage-limit", "a11y_name").as_deref(),
        Some("Pictures and plugins, Keep up to, 256 MB")
    );
    assert_eq!(
        says(&mut shell, "storage-clear", "a11y_name").as_deref(),
        Some("Clear pictures and plugins")
    );
    // Numbers that change are not announced; that there is nothing left is.
    assert_eq!(says(&mut shell, "storage-kept", "a11y_role"), None);
    shell.click("storage-clear");
    shell.pass();
    assert_eq!(
        says(&mut shell, "storage-kept", "a11y_role").as_deref(),
        Some("status")
    );
    let mut shell = in_state("no-place", SIZES[0]);
    assert_eq!(says(&mut shell, "storage-kept", "a11y_role"), None);
}

#[test]
fn no_page_of_settings_scrolls_at_the_height_the_design_is_drawn_at() {
    // Each page ends above the bottom edge of the window: the one more
    // setting did not make Appearance scroll, because it is on a page of
    // its own. App and notifications has more cards than fit; which of them
    // are on show is in `app_page.rs`.
    let fits = |page: &SettingsPage| *page != SettingsPage::AppAndNotifications;
    for page in SettingsPage::ALL.into_iter().filter(fits) {
        let mut shell = Harness::settings(page);
        let bounds = shell.bounds("settings-page");
        assert!(
            bounds.1 + bounds.3 <= common::HEIGHT as f32,
            "{page:?}: {bounds:?}"
        );
    }
}
