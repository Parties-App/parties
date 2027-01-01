//! What a draft is compared with: whatever becomes of the setting, and however
//! long nobody looked at it, a change is one the party does not have.

use super::*;

const KINDS: [Kind; 6] = [
    Kind::Text,
    Kind::Number,
    Kind::Toggle,
    Kind::Choice,
    Kind::Secret,
    Kind::Roles,
];

/// The setting this is about.
const KEY: &str = "one";

/// What the party has for a setting of this kind, and what is put there.
fn values(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Text | Kind::Unspecified => ("blue", "red"),
        Kind::Number => ("50", "71"),
        Kind::Toggle => ("true", "false"),
        Kind::Choice => ("calm", "quick"),
        Kind::Secret => ("", "swordfish"),
        Kind::Roles => ("72", "72,71"),
    }
}

fn one(kind: Kind, value: &str) -> ListedPlugin {
    with_settings(MUSIC, vec![setting(KEY, kind, value)])
}

fn page_of(kind: Kind) -> Page {
    let mut page = Page::with(&[one(kind, values(kind).0), listed(POKER, "Poker")]);
    has_roles(&mut page, &[HOSTS, GUESTS]);
    page.turn();
    page
}

/// Puts the other value there, as the user does.
fn change_it(page: &mut Page, kind: Kind) {
    let setting = name(KEY);
    match kind {
        Kind::Toggle => {
            page.press(PluginCommand::TurnSetting { setting, on: false });
        }
        Kind::Choice => {
            page.press(PluginCommand::OpenChoices(setting));
            page.go(Command::ChooseListOption(1));
        }
        Kind::Roles => {
            page.press(PluginCommand::ChooseRoles(setting));
            page.go(Command::Pick(HOSTS));
            page.go(Command::AcceptPrompt);
        }
        _ => {
            page.press(PluginCommand::ReplaceSecret(setting));
            page.types(KEY, values(kind).1);
        }
    }
}

fn leave_the_page(page: &mut Page) {
    page.go(Command::ShowPartySettings(PartySettingsPage::Roles));
}

fn open_it_again(page: &mut Page, with: ListedPlugin) {
    page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
    page.lists(&[with, listed(POKER, "Poker")]);
}

type Way = (&'static str, fn(&mut Page, ListedPlugin));

/// How the party comes to have something else.
const WAYS: [Way; 3] = [
    ("the page is open", |page, now| page.now_has(now)),
    ("the page was left", |page, now| {
        leave_the_page(page);
        open_it_again(page, now);
    }),
    ("the plugin was read", |page, now| {
        page.now_has(read());
        page.now_has(now);
    }),
];

fn sent(page: &mut Page) -> Vec<(String, Option<String>)> {
    page.save();
    page.saved().1
}

/// A number is no role, and a text no number, whatever it says.
#[test]
fn what_was_put_into_one_kind_is_never_of_another() {
    for (way, comes) in WAYS {
        for from in KINDS {
            for to in KINDS {
                let mut page = page_of(from);
                change_it(&mut page, from);
                comes(&mut page, one(to, values(to).0));
                let case = format!("{from:?} to {to:?}, {way}");
                if from == to {
                    let value = match from {
                        Kind::Secret => "secret swordfish",
                        _ => values(from).1,
                    };
                    assert_eq!(sent(&mut page), [change(KEY, value)], "{case}");
                    continue;
                }
                assert_eq!(page.field(KEY), values(to).0, "{case}");
                assert_eq!(page.unsaved(), None, "{case}");
                page.save();
                assert!(page.asked.iter().all(is_list), "{case}");
            }
        }
    }
}

/// Somebody else did the same, or the setting is gone: there is no change, and
/// none comes back with the next list.
#[test]
fn a_change_the_party_has_by_now_is_none() {
    for (way, comes) in WAYS {
        for kind in KINDS.into_iter().filter(|kind| *kind != Kind::Secret) {
            for now in [
                one(kind, values(kind).1),
                with_settings(MUSIC, vec![setting("other", Kind::Text, "")]),
            ] {
                let mut page = page_of(kind);
                change_it(&mut page, kind);
                comes(&mut page, now);
                assert_eq!(page.unsaved(), None, "{kind:?}, {way}");
                page.now_has(one(kind, values(kind).0));
                assert_eq!(page.field(KEY), values(kind).0, "{kind:?}, {way}");
                assert_eq!(page.unsaved(), None, "{kind:?}, {way}");
            }
        }
    }
}

/// The save goes on while nobody looks at the page. By the next list it is
/// told what the party has, whether its answer came or not.
#[test]
fn a_save_that_ends_while_the_page_is_away_is_over_or_to_be_sent_again() {
    for kind in KINDS {
        for (is_answered, has_it) in [(true, true), (false, true), (false, false)] {
            let mut page = page_of(kind);
            change_it(&mut page, kind);
            page.save();
            let (save, changes) = page.saved();
            leave_the_page(&mut page);
            let lost = || Err(RequestError::Disconnected);
            page.save_ends(save, if is_answered { Ok(()) } else { lost() });
            let (before, after) = values(kind);
            let now = if has_it { after } else { before };
            open_it_again(&mut page, one(kind, now));
            let case = format!("{kind:?}, answered {is_answered}, taken {has_it}");
            // Of a secret a list does not say which one the party has.
            if has_it && (is_answered || kind != Kind::Secret) {
                assert_eq!(page.unsaved(), None, "{case}");
                assert!(!page.row(KEY).is_replaced, "{case}");
            } else {
                assert_eq!(sent(&mut page), changes, "{case}");
            }
        }
    }
}

/// The answer got lost, and before or after that the old value was typed once
/// more: that is a change if the party took what was sent, and none if it did
/// not.
#[test]
fn what_is_put_back_when_an_answer_got_lost_waits_for_the_list() {
    for (has, is_change) in [("71", true), ("50", false)] {
        for is_typed_first in [true, false] {
            let mut page = page_of(Kind::Number);
            page.types(KEY, "71");
            page.save();
            let (save, _) = page.saved();
            let back = |page: &mut Page| {
                page.types(KEY, "50");
                page.press(PluginCommand::LeaveSetting(name(KEY)));
            };
            if is_typed_first {
                back(&mut page);
            }
            page.save_ends(save, Err(RequestError::Disconnected));
            page.turn();
            if !is_typed_first {
                back(&mut page);
            }
            page.now_has(one(Kind::Number, has));
            assert_eq!(page.field(KEY), "50", "the party has {has}");
            assert_eq!(page.unsaved().is_some(), is_change, "the party has {has}");
            // From here on all is known again.
            page.now_has(one(Kind::Number, "60"));
            let shows = if is_change { "50" } else { "60" };
            assert_eq!(page.field(KEY), shows, "the party had {has}");
        }
    }
}

/// Another setting is saved before the list says what became of it: it is not
/// sent, and not forgotten either.
#[test]
fn what_nobody_knows_of_outlasts_another_save() {
    let mut page = page();
    page.types("chips", "71");
    page.save();
    let (save, _) = page.saved();
    page.types("chips", "50");
    page.save_ends(save, Err(RequestError::Disconnected));
    page.types("name", "red");
    page.save();
    let (save, changes) = page.saved();
    assert_eq!(changes, [change("name", "red")]);
    page.save_ends(save, Ok(()));
    let mut now = with("chips", |chips| chips.value = "71".to_owned());
    now.settings[0].value = "red".to_owned();
    // The one that was asked for before the second save says nothing.
    page.now_has(music());
    page.now_has(now);
    page.save();
    assert_eq!(page.saved().1, [change("chips", "50")]);
}

/// Said of the bounds of before, which nobody knew of any more.
#[test]
fn what_was_wrong_is_judged_by_the_bounds_there_are_now() {
    let wider = |most: f64| {
        let mut setting = setting(KEY, Kind::Number, "50");
        setting.most = most;
        with_settings(MUSIC, vec![setting])
    };
    for (way, comes) in WAYS {
        let mut page = page_of(Kind::Number);
        page.types(KEY, "500");
        page.press(PluginCommand::LeaveSetting(name(KEY)));
        comes(&mut page, wider(100.0));
        assert!(page.row(KEY).is_wrong(), "the same bounds, {way}");
        comes(&mut page, wider(200.0));
        let says = page.row(KEY).fault_text();
        assert_eq!(says.as_deref(), Some("From 0 to 200."), "{way}");
        comes(&mut page, wider(1000.0));
        assert!(!page.row(KEY).is_wrong(), "{way}");
        assert_eq!(sent(&mut page), [change(KEY, "500")], "{way}");
    }
}

/// The window finds nothing wrong with it, and the party did: that stands for
/// as long as the setting is what it was. What a choice is called is no matter.
#[test]
fn what_the_party_refused_stays_refused_under_the_same_bounds() {
    for (way, comes) in WAYS {
        let mut page = page_of(Kind::Choice);
        change_it(&mut page, Kind::Choice);
        page.save();
        let (save, _) = page.saved();
        page.save_ends(save, Err(refuses(KEY, PluginSettingFault::NotAValue)));
        let mut now = one(Kind::Choice, "calm");
        now.settings[0].choices[1].label = "Fast".to_owned();
        comes(&mut page, now.clone());
        assert!(page.row(KEY).is_wrong(), "{way}");
        now.settings[0].choices.remove(0);
        comes(&mut page, now);
        assert!(!page.row(KEY).is_wrong(), "{way}");
    }
}

/// The party refused it, and by now has it: nothing is to be saved, and
/// nothing is wrong.
#[test]
fn nothing_is_wrong_with_what_the_party_has() {
    let mut page = page_of(Kind::Number);
    page.types(KEY, "71.0");
    page.save();
    let (save, _) = page.saved();
    page.save_ends(save, Err(refuses(KEY, PluginSettingFault::Unspecified)));
    assert!(page.unsaved().is_some());
    page.now_has(one(Kind::Number, "71"));
    assert_eq!(page.unsaved(), None);
    assert_eq!(page.row(KEY).fault_text(), None);
}

/// The party does not say what the settings are, and the bar counts what would
/// be sent: no field that is open and empty, and no number in other words.
#[test]
fn only_changes_are_counted_while_the_plugin_is_read() {
    for (key, text) in [("token", ""), ("chips", "50.0"), ("name", " blue ")] {
        for is_alone in [true, false] {
            let mut page = page();
            page.press(PluginCommand::ReplaceSecret(name(key)));
            page.types(key, text);
            if !is_alone {
                page.types("chips", "70");
            }
            page.now_has(read());
            let waits = page.settings().map_or(0, |settings| settings.waiting);
            let others = usize::from(!is_alone);
            assert_eq!(waits, others, "{key}");
            assert_eq!(page.unsaved().is_some(), !is_alone, "{key}");
            // Nobody was in the field meanwhile.
            page.now_has(music());
            assert!(!page.row("token").is_replaced);
            assert_eq!(page.field("name"), "blue");
        }
    }
}

/// A switch that became a field under the press.
#[test]
fn a_press_on_a_switch_is_nothing_to_another_kind() {
    for kind in KINDS.into_iter().filter(|kind| *kind != Kind::Toggle) {
        let mut page = page_of(kind);
        let setting = name(KEY);
        page.press(PluginCommand::TurnSetting { setting, on: true });
        assert_eq!(page.unsaved(), None, "{kind:?}");
    }
}

/// An empty field asks for the value of the plugin. Where the party has that
/// already it is no change, and the field shows it once it is left.
#[test]
fn an_empty_field_is_no_change_where_nobody_gave_a_value() {
    let of_the_plugin = || {
        let mut plugin = one(Kind::Text, "blue");
        plugin.settings[0].is_set = false;
        plugin
    };
    let mut page = page_of(Kind::Text);
    page.types(KEY, "");
    page.save();
    let (save, changes) = page.saved();
    assert_eq!(changes, [(KEY.to_owned(), None)]);
    page.save_ends(save, Err(RequestError::Disconnected));
    page.now_has(of_the_plugin());
    assert_eq!(page.unsaved(), None, "the party did it");
    page.press(PluginCommand::LeaveSetting(name(KEY)));
    assert_eq!(page.field(KEY), "blue");
}
