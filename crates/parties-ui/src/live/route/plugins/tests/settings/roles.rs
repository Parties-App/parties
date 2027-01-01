//! The roles of a setting.

use super::*;
use crate::live::testing::ME;
use crate::model::{Picker, Prompt};

fn dealers(value: &str) -> ListedPlugin {
    with_settings(MUSIC, vec![setting("dealers", Kind::Roles, value)])
}

fn page_of(value: &str) -> Page {
    let mut page = Page::with(&[dealers(value)]);
    has_roles(&mut page, &[HOSTS, GUESTS]);
    page.turn();
    page
}

fn chosen(page: &Page) -> Vec<u64> {
    let row = page.row("dealers");
    row.roles.iter().map(|role| role.id.0).collect()
}

fn choose(page: &mut Page) -> Picker {
    page.press(PluginCommand::ChooseRoles(name("dealers")));
    match &page.view.prompt {
        Some(Prompt::Pick(picker)) => picker.clone(),
        other => panic!("no dialog: {other:?}"),
    }
}

fn done(page: &mut Page) {
    page.go(Command::AcceptPrompt);
}

#[test]
fn they_are_ticked_in_a_dialog_and_wait_as_all_changes_do() {
    let mut page = page_of(&HOSTS.to_string());
    assert_eq!(chosen(&page), [HOSTS]);
    let picker = choose(&mut page);
    let rows: Vec<(u64, bool)> = (picker.rows.iter())
        .map(|row| (row.id, row.checked))
        .collect();
    assert!(rows.contains(&(HOSTS, true)) && rows.contains(&(GUESTS, false)));
    assert!(
        rows.contains(&(EVERYONE, false)) && rows.len() == 3,
        "{rows:?}"
    );
    page.go(Command::Pick(GUESTS));
    assert_eq!(chosen(&page), [HOSTS], "not before the dialog is through");
    done(&mut page);
    assert!(page.view.prompt.is_none());
    assert_eq!(chosen(&page), [HOSTS, GUESTS]);
    assert!(page.asked.is_empty());
    page.save();
    assert_eq!(page.saved().1, [change("dealers", "71,72")]);
}

#[test]
fn none_is_no_value() {
    let mut page = page_of(&HOSTS.to_string());
    choose(&mut page);
    page.go(Command::Pick(HOSTS));
    done(&mut page);
    page.save();
    assert_eq!(page.saved().1, [("dealers".to_owned(), None)]);
}

/// It has no badge, and is left out by the next change; until then nothing is
/// changed.
#[test]
fn a_role_that_is_gone_is_said_and_left_out_by_the_next_change() {
    let mut page = page_of("71,99");
    let row = page.row("dealers");
    assert!(row.role_gone);
    assert_eq!(chosen(&page), [HOSTS]);
    assert_eq!(page.unsaved(), None);
    choose(&mut page);
    done(&mut page);
    assert_eq!(page.unsaved(), None, "the same roles are no change");
    choose(&mut page);
    page.go(Command::Pick(GUESTS));
    done(&mut page);
    page.save();
    assert_eq!(page.saved().1, [change("dealers", "71,72")]);
}

/// The role is deleted after it was chosen and before the save.
#[test]
fn a_chosen_role_that_is_deleted_is_not_sent() {
    let mut page = page_of("");
    choose(&mut page);
    page.go(Command::Pick(HOSTS));
    page.go(Command::Pick(GUESTS));
    done(&mut page);
    has_roles(&mut page, &[HOSTS]);
    page.turn();
    assert_eq!(chosen(&page), [HOSTS]);
    page.save();
    assert_eq!(page.saved().1, [change("dealers", "71")]);
}

/// The party refuses a role that was deleted while the save was on its way:
/// it is said, and once the role is out of the value it can be saved.
#[test]
fn a_refusal_for_a_role_that_is_gone_does_not_block_for_ever() {
    let mut page = page_of("");
    choose(&mut page);
    page.go(Command::Pick(HOSTS));
    page.go(Command::Pick(GUESTS));
    done(&mut page);
    page.save();
    let (save, _) = page.saved();
    page.save_ends(
        save,
        Err(refuses("dealers", PluginSettingFault::NoSuchRole)),
    );
    assert!(page.row("dealers").is_wrong());
    has_roles(&mut page, &[HOSTS]);
    page.turn();
    let row = page.row("dealers");
    let says = "One of these roles was just deleted. Look again, then save.";
    assert_eq!(row.fault_text().as_deref(), Some(says));
    assert!(!row.is_wrong());
    page.save();
    assert_eq!(page.saved().1, [change("dealers", "71")]);
}

/// The same when the role goes first and the refusal comes after it.
#[test]
fn the_order_of_the_refusal_and_the_deletion_does_not_matter() {
    let mut page = page_of("");
    choose(&mut page);
    page.go(Command::Pick(HOSTS));
    page.go(Command::Pick(GUESTS));
    done(&mut page);
    page.save();
    let (save, _) = page.saved();
    has_roles(&mut page, &[HOSTS]);
    page.turn();
    page.save_ends(
        save,
        Err(refuses("dealers", PluginSettingFault::NoSuchRole)),
    );
    let row = page.row("dealers");
    assert!(row.fault_text().is_some() && !row.is_wrong());
    page.save();
    assert_eq!(page.saved().1, [change("dealers", "71")]);
}

#[test]
fn the_dialog_goes_with_its_setting_and_with_the_page() {
    type Ends = fn(&mut Page);
    let ends: [Ends; 3] = [
        |page| page.now_has(with_settings(MUSIC, all())),
        |page| {
            page.go(Command::ShowPartySettings(PartySettingsPage::Roles));
        },
        |page| {
            let party = data(&mut page.sources);
            party.owner_id = ME + 1;
            party.server_permissions = Permissions::EMPTY;
            page.turn();
        },
    ];
    for end in ends {
        let mut page = page_of("71");
        choose(&mut page);
        end(&mut page);
        assert!(page.view.prompt.is_none());
    }
}

/// Ticks a role, or takes its tick away, and is done.
fn press(page: &mut Page, id: u64) {
    choose(page);
    page.go(Command::Pick(id));
    done(page);
}

/// The one role that was added is deleted: nothing is changed any more, also
/// where the party names another one that is gone, and the next list is shown.
#[test]
fn a_change_goes_with_the_only_role_it_added() {
    const FILMS: u64 = 73;
    for (had, has) in [("71", "71,73"), ("71,99", "71,73,99")] {
        for is_left in [false, true] {
            let mut page = page_of(had);
            press(&mut page, GUESTS);
            assert!(page.unsaved().is_some());
            if is_left {
                page.go(Command::ShowPartySettings(PartySettingsPage::Roles));
            }
            has_roles(&mut page, &[HOSTS]);
            page.turn();
            if is_left {
                page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
                page.lists(&[dealers(had)]);
            }
            assert_eq!(chosen(&page), [HOSTS], "{had}");
            assert_eq!(page.unsaved(), None, "{had}");
            has_roles(&mut page, &[HOSTS, FILMS]);
            page.turn();
            page.now_has(dealers(has));
            assert_eq!(chosen(&page), [HOSTS, FILMS], "{had}");
            assert_eq!(page.unsaved(), None, "{had}");
            page.save();
            assert!(page.asked.iter().all(is_list), "{had}");
        }
    }
}

/// The party reads the plugin, and the role that was added is deleted
/// meanwhile: nothing waits any more.
#[test]
fn a_role_that_is_deleted_while_the_plugin_is_read_does_not_wait() {
    let mut page = page_of("71");
    press(&mut page, GUESTS);
    page.now_has(read());
    assert!(page.unsaved().is_some());
    has_roles(&mut page, &[HOSTS]);
    page.turn();
    assert_eq!(page.unsaved(), None);
    // Nor does one that was to be taken out, and is gone all the same.
    let mut page = page_of("71,72");
    press(&mut page, GUESTS);
    page.now_has(read());
    assert!(page.unsaved().is_some());
    has_roles(&mut page, &[HOSTS]);
    page.turn();
    assert_eq!(page.unsaved(), None);
}

/// The party refused a role that was deleted, and without it nothing is to be
/// saved: "then save" is said of nothing then. Once the value is no change,
/// the refusal is a notice.
#[test]
fn a_refusal_goes_with_the_change_it_was_of() {
    for role_goes_first in [false, true] {
        let mut page = page_of("71,99");
        press(&mut page, GUESTS);
        page.save();
        let (save, _) = page.saved();
        let refused = Err(refuses("dealers", PluginSettingFault::NoSuchRole));
        if role_goes_first {
            has_roles(&mut page, &[HOSTS]);
            page.turn();
            assert!(page.settings().unwrap().saving, "its save is on its way");
            page.save_ends(save, refused);
            assert_eq!(page.toasts().len(), 1);
            assert!(page.settings().unwrap().focus.is_none());
        } else {
            page.save_ends(save, refused);
            assert!(page.row("dealers").is_wrong());
            has_roles(&mut page, &[HOSTS]);
            page.turn();
        }
        assert_eq!(chosen(&page), [HOSTS]);
        assert_eq!(page.row("dealers").fault_text(), None);
        assert_eq!(page.unsaved(), None);
        for _ in 0..2 {
            page.now_has(dealers("71,99"));
            assert_eq!(page.row("dealers").fault_text(), None);
        }
    }
}

/// A role that came while the dialog was open, and that somebody else chose:
/// the dialog did not show it, so "Done" says nothing of it.
#[test]
fn a_role_the_dialog_did_not_show_stays_as_it_was() {
    const FILMS: u64 = 73;
    let mut page = page_of("71");
    choose(&mut page);
    has_roles(&mut page, &[HOSTS, GUESTS, FILMS]);
    page.turn();
    page.now_has(dealers("71,73"));
    page.go(Command::Pick(GUESTS));
    done(&mut page);
    assert_eq!(chosen(&page), [HOSTS, FILMS, GUESTS]);
    page.save();
    assert_eq!(page.saved().1, [change("dealers", "71,73,72")]);
}
