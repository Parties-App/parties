use super::*;
use crate::fixtures::party_plugins::setting_row;
use crate::model::SettingRefused;

fn text(most: u32) -> SettingKind {
    SettingKind::Text {
        most,
        default: None,
    }
}

fn number(least: f64, most: f64, step: Option<f64>) -> SettingKind {
    SettingKind::Number {
        least,
        most,
        step,
        default: None,
    }
}

fn row(key: &str, kind: SettingKind, saved: &str, typed: &str) -> SettingRow {
    let row = setting_row(key, ("Label", ""), kind, saved).with_text(typed);
    SettingRow {
        is_set: true,
        ..row
    }
}

fn settings(rows: Vec<SettingRow>) -> PluginSettings {
    PluginSettings {
        party: PartyId(1),
        plugin: "org.example.music".to_owned(),
        name: "Music".to_owned(),
        rows,
        waiting: 0,
        rests: false,
        saving: false,
        focus: None,
        choosing: None,
    }
}

fn refused(mut row: SettingRow, fault: PluginSettingFault) -> SettingRow {
    let of = row.text.clone();
    row.refused = Some(SettingRefused { fault, of });
    row
}

const SECRET: SettingKind = SettingKind::Secret { most: 20 };

#[test]
fn only_what_the_party_would_keep_otherwise_is_a_change() {
    let plain = |text: &str| Ok(Some(SettingChange::Value(SettingText::plain(text))));
    let of = |kind, saved: &str, typed: &str| row("a", kind, saved, typed).change();
    assert_eq!(of(text(9), "blue", "blue"), Ok(None));
    assert_eq!(of(text(9), "blue", "  blue "), Ok(None), "kept as it is");
    assert_eq!(of(text(9), "blue", " red "), plain("red"));
    assert_eq!(of(text(9), "blue", ""), Ok(Some(SettingChange::Default)));
    assert_eq!(of(text(9), "blue", "  "), Ok(Some(SettingChange::Default)));
    assert_eq!(of(number(0.0, 9.0, None), "5", "5.0"), Ok(None));
    assert_eq!(of(number(0.0, 9.0, None), "5", "06"), plain("6"));
}

/// An empty field asks for what the plugin has, and that is there already.
#[test]
fn empty_is_no_change_where_nobody_gave_a_value() {
    for typed in ["", "  "] {
        let mut row = row("a", text(9), "blue", typed);
        row.is_set = false;
        assert_eq!(row.change(), Ok(None));
    }
}

#[test]
fn a_secret_is_a_change_only_with_a_text() {
    let of = |typed: &str| row("a", SECRET, "", typed).change();
    assert_eq!(of(""), Ok(None));
    let secret = SettingChange::Value(SettingText::secret("swordfish"));
    assert_eq!(of("swordfish"), Ok(Some(secret)));
}

/// It goes to the party in the field for secrets, and its text is in no
/// `Debug` of what holds it here.
#[test]
fn a_secret_is_sent_as_one_and_never_printed() {
    let row = row("token", SECRET, "", "swordfish");
    let refused = refused(row.clone(), PluginSettingFault::NotALine);
    let all = settings(vec![row, refused]);
    for printed in [
        format!("{all:?}"),
        format!("{:?}", all.rows[0].change()),
        format!("{:#?}", all.rows[1].refused),
    ] {
        assert!(!printed.contains("swordfish"), "{printed}");
    }
    let sent = all.request();
    let sent = &sent.changes[0];
    let Some(Value::Secret(secret)) = &sent.value else {
        panic!("not sent as a secret");
    };
    assert_eq!(secret.value, "swordfish");
    // What goes out is printed without it as well.
    let request = all.request();
    assert!(!format!("{request:?}").contains("swordfish"));
}

#[test]
fn every_fault_has_its_words() {
    use PluginSettingFault as Fault;
    let choice = SettingKind::Choice {
        choices: Vec::new(),
        default: None,
    };
    let of = |fault, kind| {
        let row = refused(row("a", kind, "", "x"), fault);
        row.fault_text().expect("it is said")
    };
    assert_eq!(of(Fault::TooLong, text(40)), "40 characters at most.");
    assert_eq!(of(Fault::TooLong, SECRET), "20 characters at most.");
    let one_line = "One line of plain text, please.";
    assert_eq!(of(Fault::NotALine, text(40)), one_line);
    let whole = number(0.0, 100.0, Some(5.0));
    assert_eq!(
        of(Fault::NotANumber, whole.clone()),
        "This is not a number."
    );
    assert_eq!(of(Fault::OutOfRange, whole.clone()), "From 0 to 100.");
    let step = "Only 0, 5 and so on, up to 100.";
    assert_eq!(of(Fault::NotAStep, whole), step);
    assert_eq!(of(Fault::NotAValue, choice), "Choose one of the values.");
    let roles = || SettingKind::Roles;
    assert_eq!(of(Fault::TooManyRoles, roles()), "250 roles at most.");
    let gone = "One of these roles was just deleted. Look again, then save.";
    assert_eq!(of(Fault::NoSuchRole, roles()), gone);
    let unknown = "The party did not accept that value.";
    for fault in [Fault::Unspecified, Fault::Unknown, Fault::Kind] {
        assert_eq!(of(fault, text(9)), unknown);
    }
    // One that does not go with the setting is no reason to fail.
    assert_eq!(of(Fault::NotAStep, text(9)), unknown);
}

#[test]
fn the_bounds_of_a_number_are_read_by_a_person() {
    let of = |least, most, step| bounds(&number(least, most, step));
    assert_eq!(
        of(0.1, 0.7, Some(0.2)),
        "Only 0.1, 0.3 and so on, up to 0.7."
    );
    assert_eq!(of(-0.0, 1.5, None), "From 0 to 1.5.");
    assert_eq!(of(-1e300, 1e300, None), "From -1e300 to 1e300.");
    assert_eq!(bounds(&text(9)), "");
}

/// What was said of one value is not said of the next.
#[test]
fn a_fault_goes_with_the_value_it_was_said_of() {
    let wrong = refused(row("a", text(3), "", "blue"), PluginSettingFault::TooLong);
    assert!(wrong.is_wrong() && wrong.fault_text().is_some());
    let typed_on = wrong.with_text("blu");
    assert!(!typed_on.is_wrong() && typed_on.fault_text().is_none());
}

#[test]
fn the_bar_says_what_is_changed_and_what_keeps_a_save_back() {
    let line = |rows| settings(rows).unsaved();
    let change = |line: &str| Some(SettingsUnsaved::Change(line.to_owned()));
    let changed = |key: &str| row(key, text(9), "blue", "red");
    assert_eq!(line(vec![row("a", text(9), "blue", "blue")]), None);
    assert_eq!(line(vec![changed("a")]), change("Music: Label"));
    let two = vec![changed("a"), changed("b")];
    assert_eq!(line(two), change("Music: 2 settings"));
    // A value that is wrong and not looked at yet is a change as well.
    let too_long = vec![row("a", text(3), "", "blue")];
    assert_eq!(line(too_long), change("Music: Label"));
    let wrong = refused(row("a", text(3), "", "blue"), PluginSettingFault::TooLong);
    let problem = SettingsUnsaved::Problem("One of the settings is not right.");
    assert_eq!(line(vec![changed("b"), wrong]), Some(problem));
    // The party does not say what its settings are, and some are changed.
    let waiting = PluginSettings {
        waiting: 1,
        ..settings(Vec::new())
    };
    assert_eq!(waiting.unsaved(), change("Music: 1 setting"));
}

/// Each of them may be as long as a text may be, and all of them together are
/// more than one request carries: none of them is to blame.
#[test]
fn too_much_text_at_once_is_said_and_no_field_marked() {
    let long = "\u{1f600}".repeat(1000);
    let rows = |count: usize| {
        let rows = (0..count).map(|n| row(&format!("a{n}"), text(1024), "", &long));
        settings(rows.collect())
    };
    let says = |count| rows(count).unsaved();
    assert!(matches!(says(15), Some(SettingsUnsaved::Change(_))));
    let all = rows(32);
    assert!(all.rows.iter().all(|row| row.change().is_ok()));
    let too_much = "This is too much text to save at once. Shorten some of it.";
    assert_eq!(all.unsaved(), Some(SettingsUnsaved::Problem(too_much)));
    assert!(all.rows.iter().all(|row| row.fault_text().is_none()));
}
