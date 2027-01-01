//! A secret is given, replaced and dropped, and never shown.

use super::*;

const TYPED: &str = "swordfish";

fn has(page: &Page, text: &str) -> bool {
    let all = format!("{:?} {:?}", page.view, page.state());
    all.contains(text)
}

#[test]
fn one_that_is_there_opens_its_field_when_it_is_replaced() {
    let mut page = page();
    assert!(page.row("token").is_set && !page.row("token").is_replaced);
    page.press(PluginCommand::ReplaceSecret(name("token")));
    let row = page.row("token");
    assert!(row.is_replaced && row.text.is_empty());
    assert_eq!(page.settings().unwrap().focus.unwrap().key, "token");
    // Nothing is typed yet: that is no change, and is not sent.
    assert_eq!(page.unsaved(), None);
    page.types("name", "red");
    page.save();
    let (save, changes) = page.saved();
    assert_eq!(changes, [change("name", "red")]);
    page.save_ends(save, Ok(()));
    assert!(!page.row("token").is_replaced);
}

/// It leaves as a secret, is nowhere in what the window holds after that, and
/// the setting says that there is one.
#[test]
fn it_is_sent_once_and_kept_nowhere() {
    let mut token = all();
    token[4].is_set = false;
    token[4].is_missing = true;
    let mut page = Page::with(&[with_settings(MUSIC, token)]);
    page.types("token", TYPED);
    assert!(!has(&page, TYPED), "not while it is typed");
    page.save();
    let printed = format!("{:?}", page.asked);
    assert!(!printed.contains(TYPED), "{printed}");
    let (save, changes) = page.saved();
    assert_eq!(changes, [change("token", "secret swordfish")]);
    page.save_ends(save, Ok(()));
    let row = page.row("token");
    assert!(row.text.is_empty() && row.is_set && !row.is_missing);
    assert!(!has(&page, TYPED));
    assert!(
        page.view
            .admin
            .plugins
            .draft(SessionKey(1), MUSIC)
            .is_none()
    );
}

#[test]
fn a_refused_one_stays_in_its_field_and_out_of_what_is_said() {
    let mut page = page();
    page.press(PluginCommand::ReplaceSecret(name("token")));
    page.types("token", TYPED);
    page.save();
    let (save, _) = page.saved();
    page.save_ends(save, Err(refuses("token", PluginSettingFault::NotALine)));
    assert_eq!(page.field("token"), TYPED);
    assert!(page.row("token").is_wrong());
    assert!(!has(&page, TYPED));
}

/// A server that says one all the same.
#[test]
fn one_the_server_says_is_not_shown() {
    let told = with("token", |token| token.value = TYPED.to_owned());
    let page = Page::with(&[told]);
    assert!(page.field("token").is_empty());
    let row = page.row("token");
    assert!(row.saved.is_empty());
}

/// A list while it is typed does not close the field.
#[test]
fn a_new_list_leaves_it_alone() {
    let mut page = page();
    page.press(PluginCommand::ReplaceSecret(name("token")));
    page.now_has(music());
    assert!(page.row("token").is_replaced);
    page.types("token", TYPED);
    page.now_has(music());
    assert_eq!(page.field("token"), TYPED);
}
