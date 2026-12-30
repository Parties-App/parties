//! What somebody may write into a setting, and what a plugin asks for in
//! writing.

use parties_plugin_api::NetworkRule;
use parties_plugin_api::limits::{MAX_SETTING_CHARS, MAX_SETTING_ROLES};
use parties_plugin_api::manifest::{
    Asked, AskedError, Capability, Choice, SettingKind, ValueError,
};
use parties_proto::limits::MAX_PLUGIN_SETTING_LEN;
use proptest::prelude::*;

use crate::made::Plugin;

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

    /// What a plugin asks for reads back as what it was.
    #[test]
    fn what_is_asked_for_is_read_back(text in "(network )?[a-z:/.*0-9-]{0,30}") {
        if let Ok(asked) = text.parse::<Asked>() {
            prop_assert_eq!(asked.to_string().parse(), Ok(asked));
        }
    }
}

#[test]
fn a_manifest_says_what_it_asks_for() {
    let package = Plugin::music().read().expect("a plugin");
    let asked = package.manifest().capabilities.asked();
    let written: Vec<_> = asked.iter().map(ToString::to_string).collect();
    assert_eq!(
        written,
        [
            "voice-play",
            "commands",
            "network api.soundcloud.com",
            "network *.soundcloud.com",
            "network *.sndcdn.com",
        ]
    );
    for (text, asked) in written.iter().zip(asked) {
        assert_eq!(text.parse(), Ok(asked));
    }
    for capability in Capability::ALL {
        let asked = Asked::For(capability);
        assert_eq!(asked.to_string().parse(), Ok(asked));
    }
    assert_eq!("dance".parse::<Asked>(), Err(AskedError::Unknown));
    assert_eq!("network".parse::<Asked>(), Err(AskedError::Unknown));
    assert!(matches!(
        "network ftp://a.b:1".parse::<Asked>(),
        Err(AskedError::Network(_))
    ));
    assert_eq!(
        Asked::Network(NetworkRule::parse("*").expect("a rule")).to_string(),
        "network *"
    );
}

#[test]
fn a_package_has_its_words_in_english() {
    let package = Plugin::music().read().expect("a plugin");
    assert_eq!(package.english("plugin-name"), Some("Music"));
    assert_eq!(
        package.english("setting-client-secret"),
        Some("Secret of the application")
    );
    // What the manifest does not name is the plugin's own.
    assert_eq!(package.english("queued"), None);
    assert_eq!(package.english("nothing"), None);
}
