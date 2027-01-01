//! A new list leaves alone what was typed, as long as the setting is there.

use super::*;

#[test]
fn a_new_list_leaves_alone_what_was_typed() {
    let mut page = page();
    page.types("name", "red");
    page.now_has(with("chips", |chips| chips.value = "70".to_owned()));
    assert_eq!(page.field("name"), "red");
    assert_eq!(page.field("chips"), "70", "nobody typed here");
    page.save();
    assert_eq!(page.saved().1, [change("name", "red")]);
}

/// Somebody else saved the same, or something else: what is typed stays, and
/// is no change where it is what the party has by now.
#[test]
fn what_somebody_else_saved_is_compared_with() {
    let mut page = page();
    page.types("name", "red");
    page.now_has(with("name", |name| name.value = "green".to_owned()));
    assert_eq!(page.field("name"), "red");
    assert!(page.unsaved().is_some());
    page.now_has(with("name", |name| name.value = "red".to_owned()));
    assert_eq!(page.unsaved(), None);
    // It follows the party from here on.
    page.now_has(with("name", |name| name.value = "green".to_owned()));
    assert_eq!(page.field("name"), "green");
}

/// A field that says the same in other words is not a change that is found
/// out when the party has something else.
#[test]
fn what_was_no_change_becomes_none_by_what_somebody_else_saves() {
    let mut page = page();
    page.types("chips", "50.0");
    page.now_has(with("chips", |chips| chips.value = "70".to_owned()));
    assert_eq!(page.field("chips"), "70");
    assert_eq!(page.unsaved(), None);
}

#[test]
fn a_change_goes_with_its_setting() {
    let gone = || with_settings(MUSIC, all().into_iter().skip(1).collect());
    let other_kind = || with("name", |name| name.kind = Kind::Secret as i32);
    for now in [gone(), other_kind()] {
        let mut page = page();
        page.types("name", "red");
        page.types("chips", "70");
        page.now_has(now);
        page.now_has(music());
        assert_eq!(page.field("name"), "blue");
        assert_eq!(page.field("chips"), "70", "this one is still there");
    }
}

#[test]
fn they_go_with_the_plugin() {
    let mut page = page();
    page.types("name", "red");
    page.wait(11);
    page.lists(&[listed(POKER, "Poker")]);
    assert!(page.settings().is_none());
    page.wait(11);
    page.lists(&[music()]);
    assert_eq!(page.field("name"), "blue");
}

/// The package is read anew: for that time the party does not say what can be
/// set, and nothing is lost by it.
#[test]
fn they_wait_while_the_party_reads_the_plugin() {
    let mut page = page();
    page.types("name", "red");
    let mut read = with_settings(MUSIC, Vec::new());
    read.info.state = PluginState::Checking as i32;
    page.now_has(read);
    let settings = page.settings().expect("something waits");
    assert!(settings.rows.is_empty() && settings.rests);
    assert!(page.unsaved().is_some(), "the bar says that it waits");
    page.save();
    assert!(page.asked.iter().all(is_list), "{:?}", page.asked);
    page.now_has(music());
    assert_eq!(page.field("name"), "red");
    page.save();
    assert_eq!(page.saved().1, [change("name", "red")]);
}

/// Said of the bounds of before.
#[test]
fn what_was_wrong_is_right_by_other_bounds() {
    let mut page = page();
    page.types("chips", "500");
    page.press(PluginCommand::LeaveSetting(name("chips")));
    page.now_has(music());
    assert!(page.row("chips").is_wrong(), "the same bounds");
    page.now_has(with("chips", |chips| chips.most = 1000.0));
    assert!(!page.row("chips").is_wrong());
    page.save();
    assert_eq!(page.saved().1, [change("chips", "500")]);
}

/// The list is open over choices of before: a press takes none of them.
#[test]
fn an_open_list_of_choices_goes_with_them() {
    let mut page = page();
    page.press(PluginCommand::OpenChoices(name("pace")));
    let open = page.state().open_list.expect("it is open");
    let labels: Vec<&str> = open.options.iter().map(|one| one.label.as_str()).collect();
    assert_eq!(labels, ["CALM", "QUICK"]);
    assert!(open.options[0].selected && !open.options[1].selected);
    page.now_has(music());
    assert!(page.state().open_list.is_some(), "nothing changed");
    page.now_has(with("pace", |pace| {
        pace.choices.remove(0);
    }));
    assert!(page.state().open_list.is_none());
    page.go(Command::ChooseListOption(0));
    assert_eq!(page.unsaved(), None);
}

/// A server that lists a setting twice: the first counts.
#[test]
fn a_setting_that_comes_twice_is_one() {
    let twice = vec![
        setting("name", Kind::Text, "blue"),
        setting("name", Kind::Text, "red"),
    ];
    let page = Page::with(&[with_settings(MUSIC, twice)]);
    assert_eq!(page.settings().unwrap().rows.len(), 1);
    assert_eq!(page.field("name"), "blue");
}

/// A kind of a later version is not shown, and not sent.
#[test]
fn a_kind_this_version_does_not_know_is_left_out() {
    let mut page = Page::with(&[with("chips", |chips| chips.kind = 99)]);
    assert_eq!(page.settings().unwrap().rows.len(), 4);
    page.types("name", "red");
    page.save();
    assert_eq!(page.saved().1, [change("name", "red")]);
}
