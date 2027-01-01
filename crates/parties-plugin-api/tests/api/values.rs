//! What somebody may write into a setting.

use parties_plugin_api::limits::{MAX_SETTING_CHARS, MAX_SETTING_ROLES};
use parties_plugin_api::manifest::{Choice, SettingKind, ValueError};
use parties_proto::limits::MAX_PLUGIN_SETTING_LEN;
use parties_proto::v2::{PluginChoice, PluginSetting, PluginSettingKind};
use proptest::prelude::*;

fn number(step: Option<f64>) -> SettingKind {
    SettingKind::Number {
        least: -1.0,
        most: 1.0,
        step,
        default: Some(-0.0),
    }
}

fn choice() -> SettingKind {
    let choice = |value: &str| Choice {
        value: value.to_owned(),
        label: "label".to_owned(),
    };
    SettingKind::Choice {
        choices: vec![choice("queue"), choice("stopped")],
        default: Some("queue".to_owned()),
    }
}

const TEXT: SettingKind = SettingKind::Text {
    most: 5,
    default: None,
};
const SECRET: SettingKind = SettingKind::Secret { most: 5 };
const TOGGLE: SettingKind = SettingKind::Toggle {
    default: Some(true),
};

#[test]
fn a_value_is_kept_in_one_way() {
    for (kind, value, kept) in [
        (TEXT, "", ""),
        (TEXT, " gro\u{308}", "gr\u{f6}"),
        (SECRET, " a b ", " a b "),
        (number(None), "0.25", "0.25"),
        (number(None), "-0", "0"),
        (number(None), "+1.0", "1"),
        (number(Some(0.1)), "0.3", "0.3"),
        (TOGGLE, "false", "false"),
        (choice(), "stopped", "stopped"),
        (SettingKind::Roles, "7,007001", "7,7001"),
    ] {
        assert_eq!(kind.read(value).as_deref(), Ok(kept), "{kind:?} {value:?}");
        assert_eq!(kind.read(kept).as_deref(), Ok(kept), "{kind:?} {kept:?}");
    }
}

/// Some letters have more characters in the form they are kept in than in the
/// one they are typed in, and some have fewer.
#[test]
fn a_text_is_counted_as_it_is_kept() {
    let text = |most| SettingKind::Text {
        most,
        default: None,
    };
    let (grows, kept) = ("\u{958}".repeat(4), "\u{915}\u{93c}".repeat(4));
    assert_eq!(text(8).read(&grows), Ok(kept));
    for most in [4, 7] {
        let too_long = ValueError::TooLong { most };
        assert_eq!(text(most).read(&grows), Err(too_long));
    }
    let shrinks = "u\u{308}".repeat(5);
    assert_eq!(text(5).read(&shrinks), Ok("\u{fc}".repeat(5)));
    let longest = "x".repeat(MAX_SETTING_CHARS as usize + 1);
    assert_eq!(text(5).read(&longest), Err(ValueError::TooLong { most: 5 }));
}

/// A step may be far larger or smaller than what a fraction loses in binary.
#[test]
fn a_number_between_two_steps_is_none_of_them() {
    let steps = |step: f64| SettingKind::Number {
        least: 0.0,
        most: 1e9,
        step: Some(step),
        default: None,
    };
    for (step, on, between) in [
        (1e7, "20000000", "5"),
        (1e7, "0", "19999995"),
        (1.0, "999999999", "999999998.9999"),
        (0.1, "99999999.7", "99999999.75"),
        (0.001, "0.007", "0.0070001"),
    ] {
        assert_eq!(steps(step).read(on), Ok(on.to_owned()), "{step}");
        let refused = steps(step).read(between);
        assert_eq!(refused, Err(ValueError::Step { least: 0.0, step }));
    }
}

#[test]
fn a_value_of_another_kind_is_refused() {
    use ValueError as E;
    let range = E::Range {
        least: -1.0,
        most: 1.0,
    };
    let step = E::Step {
        least: -1.0,
        step: 0.5,
    };
    for (kind, value, error) in [
        (TEXT, "sixsix", E::TooLong { most: 5 }),
        (SECRET, "sixsix", E::TooLong { most: 5 }),
        (SECRET, "", E::Secret),
        (SECRET, "a\nb", E::Secret),
        (number(None), "", E::NotANumber),
        (number(None), "one", E::NotANumber),
        (number(None), "NaN", E::NotANumber),
        (number(None), "inf", range),
        (number(None), "1.01", range),
        (number(Some(0.5)), "0.2", step),
        (TOGGLE, "yes", E::NotAToggle),
        (TOGGLE, "", E::NotAToggle),
        (choice(), "Queue", E::NotAChoice),
        (SettingKind::Roles, "", E::NotRoles),
        (SettingKind::Roles, "0", E::NotRoles),
        (SettingKind::Roles, "+7", E::NotRoles),
        (SettingKind::Roles, "7,7", E::NotRoles),
        (SettingKind::Roles, "7,", E::NotRoles),
        (SettingKind::Roles, "18446744073709551616", E::NotRoles),
    ] {
        assert_eq!(kind.read(value), Err(error), "{kind:?} {value:?}");
    }
    assert!(matches!(TEXT.read("a\nb"), Err(E::Text(_))));
    let roles = |count: usize| {
        let ids: Vec<_> = (1..=count).map(|id| id.to_string()).collect();
        SettingKind::Roles.read(&ids.join(","))
    };
    assert!(roles(MAX_SETTING_ROLES).is_ok());
    assert_eq!(roles(MAX_SETTING_ROLES + 1), Err(E::TooManyRoles));
}

#[test]
fn a_default_is_a_value() {
    for (kind, default) in [
        (TEXT, None),
        (SECRET, None),
        (number(None), Some("0")),
        (TOGGLE, Some("true")),
        (choice(), Some("queue")),
        (SettingKind::Roles, None),
    ] {
        let written = kind.default_value();
        assert_eq!(written.as_deref(), default, "{kind:?}");
        if let Some(value) = written {
            assert_eq!(kind.read(&value), Ok(value));
        }
    }
}

proptest! {
    /// Whatever comes, what is kept is a value of the setting and fits the
    /// message it is sent in.
    #[test]
    fn what_is_kept_is_a_value_and_fits(value in "\\PC{0,40}|[0-9,.e+-]{0,30}|[\u{958}-\u{95f}u\u{308} ]{0,8}") {
        let numbers = SettingKind::Number { least: f64::MIN, most: f64::MAX, step: None, default: None };
        for kind in [TEXT, SECRET, numbers, TOGGLE, choice(), SettingKind::Roles] {
            if let Ok(kept) = kind.read(&value) {
                prop_assert!(kept.len() <= MAX_PLUGIN_SETTING_LEN);
                prop_assert_eq!(kind.read(&kept), Ok(kept.clone()));
            }
        }
    }
}

/// Whoever fills a setting in has only what the server lists of it.
#[test]
fn a_listed_setting_is_read_as_the_server_reads_it() {
    let listed = |kind: PluginSettingKind, value: &str, is_set| PluginSetting {
        kind: kind.into(),
        value: value.to_owned(),
        is_set,
        most_chars: 5,
        least: -1.0,
        most: 1.0,
        choices: ["queue", "stopped"]
            .map(|value| PluginChoice {
                value: value.to_owned(),
                label: "label".to_owned(),
            })
            .to_vec(),
        ..PluginSetting::default()
    };
    let stepped = PluginSetting {
        step: 0.1,
        ..listed(PluginSettingKind::Number, "-0", false)
    };
    for (setting, kind) in [
        (listed(PluginSettingKind::Text, "", false), TEXT),
        (listed(PluginSettingKind::Secret, "", true), SECRET),
        (listed(PluginSettingKind::Number, "-0", false), number(None)),
        (stepped, number(Some(0.1))),
        (listed(PluginSettingKind::Toggle, "true", false), TOGGLE),
        (listed(PluginSettingKind::Choice, "queue", false), choice()),
        (
            listed(PluginSettingKind::Roles, "7", true),
            SettingKind::Roles,
        ),
    ] {
        assert_eq!(SettingKind::of_listed(&setting), Some(kind), "{setting:?}");
    }
    // A value somebody gave it is not the plugin's own.
    let given = listed(PluginSettingKind::Toggle, "true", true);
    let without = SettingKind::Toggle { default: None };
    assert_eq!(SettingKind::of_listed(&given), Some(without));
    let newer = PluginSetting {
        kind: 99,
        ..PluginSetting::default()
    };
    assert_eq!(SettingKind::of_listed(&newer), None);
}
