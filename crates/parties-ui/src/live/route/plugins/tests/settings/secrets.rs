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

fn opens_it(page: &mut Page) {
    page.press(PluginCommand::ReplaceSecret(name("token")));
    assert!(page.row("token").is_replaced);
}

fn leaves_it(page: &mut Page) {
    page.press(PluginCommand::LeaveSetting(name("token")));
}

/// "Replace" that was pressed by mistake is taken back by going elsewhere,
/// also when something was typed and deleted again.
#[test]
fn an_empty_field_closes_when_nobody_is_in_it() {
    for typed in [&[][..], &[TYPED, ""]] {
        let mut page = page();
        opens_it(&mut page);
        for text in typed {
            page.types("token", text);
        }
        assert!(page.row("token").is_replaced, "somebody is in it");
        leaves_it(&mut page);
        assert!(!page.row("token").is_replaced);
        assert_eq!(page.unsaved(), None);
    }
    let mut page = page();
    opens_it(&mut page);
    page.types("token", TYPED);
    leaves_it(&mut page);
    assert_eq!(page.field("token"), TYPED, "it is a change");
}

/// The field goes off with the plugin, which is how it loses the focus.
#[test]
fn an_empty_field_closes_when_the_plugin_is_read() {
    let mut page = page();
    opens_it(&mut page);
    let mut read = music();
    read.info.state = PluginState::Checking as i32;
    page.now_has(read);
    leaves_it(&mut page);
    page.now_has(music());
    assert!(!page.row("token").is_replaced);
}

/// It was emptied and left while the one before was on its way: it closes as
/// soon as that is over, however it ended.
#[test]
fn an_empty_field_closes_when_its_save_is_over() {
    for result in [
        Ok(()),
        Err(refuses("token", PluginSettingFault::NotALine)),
        Err(RequestError::Disconnected),
    ] {
        let mut page = page();
        opens_it(&mut page);
        page.types("token", TYPED);
        page.save();
        let (save, _) = page.saved();
        page.types("token", "");
        leaves_it(&mut page);
        page.save_ends(save, result);
        assert!(!page.row("token").is_replaced);
        assert_eq!(page.unsaved(), None);
    }
}

/// What is on its way is no change that waits, and an empty field is none
/// either.
#[test]
fn an_emptied_field_does_not_wait_while_the_plugin_is_read() {
    let mut page = page();
    opens_it(&mut page);
    page.types("token", TYPED);
    page.save();
    page.types("token", "");
    page.now_has(read());
    assert_eq!(page.unsaved(), None);
}

/// The page was left by a key, and the field never heard of it.
#[test]
fn an_empty_field_closes_with_the_page() {
    let mut page = page();
    opens_it(&mut page);
    page.go(Command::ShowPartySettings(PartySettingsPage::Roles));
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.lists(&[music(), listed(POKER, "Poker")]);
    assert!(!page.row("token").is_replaced);
}

/// Somebody else took it away while its field was open: there is none to
/// replace, and the field that is there for a new one is no draft.
#[test]
fn one_that_was_taken_away_is_not_replaced() {
    let mut page = page();
    opens_it(&mut page);
    page.now_has(with("token", |token| token.is_set = false));
    page.now_has(music());
    assert!(!page.row("token").is_replaced);
}
