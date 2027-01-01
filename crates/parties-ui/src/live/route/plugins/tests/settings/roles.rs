//! The roles of a setting.

use super::*;
use crate::live::testing::table;
use crate::live::testing::{EVERYONE, ME};
use crate::model::{Picker, Prompt};
use parties_perm::Permissions;

const HOSTS: u64 = 71;
const GUESTS: u64 = 72;

fn dealers(value: &str) -> ListedPlugin {
    with_settings(MUSIC, vec![setting("dealers", Kind::Roles, value)])
}

fn has_roles(page: &mut Page, ids: &[u64]) {
    let named = ids.iter().enumerate().map(|(place, id)| {
        let position = u32::try_from(place).expect("a few") + 1;
        role(*id, &format!("role {id}"), position, Permissions::EMPTY)
    });
    let everyone = role(EVERYONE, "everyone", 0, Permissions::EMPTY);
    let roles = named.chain([everyone]).collect();
    data(&mut page.sources).roles = table(roles, |role| role.id);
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
