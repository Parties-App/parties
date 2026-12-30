//! The rules for settings and commands, of which a manifest has several.

use parties_plugin_api::LineError;
use parties_plugin_api::manifest::{Fault, SettingKind};
use parties_proto::text::TextError;

use crate::manifests::{changed, fault, rule};

/// One setting with these lines in place of the second.
fn setting(lines: &str) -> String {
    format!("key = \"start\"\nlabel = \"setting-start\"\n{lines}\n")
}

const START: &str = r#"key = "start"
kind = "choice"
label = "setting-start"
choices = [{ value = "queue", label = "start-queue" }, { value = "stopped", label = "start-stopped" }]
default = "queue"
"#;
const COMMAND: &str = "[[command]]\nname = \"play\"\nsummary = \"command-play\"\narguments = \"command-play-arguments\"\n";

#[test]
fn a_setting_has_one_of_the_kinds() {
    use SettingKind as Kind;
    for (lines, kind) in [
        (
            "kind = \"text\"",
            Kind::Text {
                most: 1024,
                default: None,
            },
        ),
        (
            "kind = \"text\"\nmost = 5\ndefault = \"größe\"",
            Kind::Text {
                most: 5,
                default: Some("größe".into()),
            },
        ),
        ("kind = \"secret\"\nmost = 1", Kind::Secret { most: 1 }),
        (
            "kind = \"number\"\nleast = 0\nmost = 1.5",
            Kind::Number {
                least: 0.0,
                most: 1.5,
                step: None,
                default: None,
            },
        ),
        (
            "kind = \"number\"\nleast = -1\nmost = 1\nstep = 0.5\ndefault = 1",
            Kind::Number {
                least: -1.0,
                most: 1.0,
                step: Some(0.5),
                default: Some(1.0),
            },
        ),
        ("kind = \"toggle\"", Kind::Toggle { default: None }),
        (
            "kind = \"toggle\"\ndefault = true",
            Kind::Toggle {
                default: Some(true),
            },
        ),
        ("kind = \"roles\"", Kind::Roles),
    ] {
        let manifest = changed(START, &setting(lines)).expect(lines);
        assert_eq!(manifest.settings[1].kind, kind);
    }
    rule(START, &setting("kind = \"color\""), "setting[2].kind");
}

#[test]
fn a_setting_keeps_the_rules_of_its_kind() {
    let characters = Fault::Range {
        least: 1,
        most: 1024,
    };
    for (lines, key, expected) in [
        (
            "kind = \"text\"\nmost = 0",
            "most",
            Some(characters.clone()),
        ),
        (
            "kind = \"text\"\nmost = 1025",
            "most",
            Some(characters.clone()),
        ),
        ("kind = \"secret\"\nmost = 1025", "most", Some(characters)),
        (
            "kind = \"text\"\nmost = 2\ndefault = \"abc\"",
            "default",
            Some(Fault::TooLong { most: 2 }),
        ),
        (
            "kind = \"secret\"\ndefault = \"a\"",
            "default",
            Some(Fault::Unknown),
        ),
        (
            "kind = \"roles\"\ndefault = \"a\"",
            "default",
            Some(Fault::Unknown),
        ),
        ("kind = \"toggle\"\nmost = 1", "most", Some(Fault::Unknown)),
        ("kind = \"number\"\nmost = 1", "least", Some(Fault::Missing)),
        ("kind = \"number\"\nleast = 1", "most", Some(Fault::Missing)),
        (
            "kind = \"number\"\nleast = nan\nmost = 1",
            "least",
            Some(Fault::Kind("a number")),
        ),
        (
            "kind = \"number\"\nleast = 0\nmost = inf",
            "most",
            Some(Fault::Kind("a number")),
        ),
        ("kind = \"number\"\nleast = 1\nmost = 1", "most", None),
        (
            "kind = \"number\"\nleast = 0\nmost = 1\nstep = 0",
            "step",
            None,
        ),
        (
            "kind = \"number\"\nleast = 0\nmost = 1\nstep = 1.5",
            "step",
            None,
        ),
        (
            "kind = \"number\"\nleast = 0\nmost = 1\ndefault = 2",
            "default",
            None,
        ),
        (
            "kind = \"number\"\nleast = 0\nmost = 10\nstep = 4\ndefault = 0.5",
            "default",
            None,
        ),
        (
            "kind = \"number\"\nleast = 1\nmost = 10\nstep = 4\ndefault = 4",
            "default",
            None,
        ),
        (
            "kind = \"number\"\nleast = 0\nmost = 1\ndefault = -0.1",
            "default",
            None,
        ),
        (
            "kind = \"toggle\"\ndefault = 1",
            "default",
            Some(Fault::Kind("true or false")),
        ),
        (
            "kind = \"choice\"",
            "choices",
            Some(Fault::TooFew { least: 2 }),
        ),
    ] {
        let fault = fault(START, &setting(lines), &format!("setting[2].{key}"));
        match expected {
            Some(expected) => assert_eq!(fault, expected, "{lines}"),
            None => assert!(matches!(fault, Fault::Rule(_)), "{lines}: {fault}"),
        }
    }
}

/// Its rule is the one of a line, held to the text as it stands there.
#[test]
fn a_default_text_is_one_plain_line() {
    let default = |text: &str| setting(&format!("kind = \"text\"\ndefault = \"{text}\""));
    for good in ["", "a", "größe, 2 × 3"] {
        changed(START, &default(good)).expect(good);
    }
    for (broken, character) in [
        (r"a\nb", '\n'),
        (r"a\u0007b", '\u{7}'),
        (r"a\u202Eb", '\u{202E}'),
    ] {
        let forbidden = TextError::Forbidden {
            character,
            index: 1,
        };
        let fault = fault(START, &default(broken), "setting[2].default");
        assert_eq!(fault, Fault::Line(forbidden.into()), "{broken}");
    }
    for broken in [
        r"\na", r"a\n", r"a\u2028", r"\ta", r"a\u0085", " a", r"u\u0308",
    ] {
        let fault = fault(START, &default(broken), "setting[2].default");
        assert_eq!(fault, Fault::Line(LineError::NotNormal), "{broken}");
    }
}

/// 0.7 is not seven times 0.1 in binary.
#[test]
fn a_default_is_a_number_of_steps_above_the_least() {
    for (least, step, default) in [
        ("0", "0.1", "0.7"),
        ("-0.3", "0.1", "0.4"),
        ("1", "3", "7"),
        ("0", "0.001", "99.999"),
        ("2", "5", "2"),
        ("0", "0.1", "99.9"),
        ("-1000000", "0.01", "99.99"),
    ] {
        let lines = format!(
            "kind = \"number\"\nleast = {least}\nmost = 100\nstep = {step}\ndefault = {default}"
        );
        changed(START, &setting(&lines)).expect(&lines);
    }
}

#[test]
fn a_choice_is_one_of_two_to_thirty_two() {
    let choices = |count: usize| {
        let choice = |index| format!("{{ value = \"v{index}\", label = \"start-queue\" }}");
        let list: Vec<String> = (0..count).map(choice).collect();
        setting(&format!(
            "kind = \"choice\"\nchoices = [{}]",
            list.join(", ")
        ))
    };
    for count in [2, 32] {
        changed(START, &choices(count)).expect("choices");
    }
    let key = "setting[2].choices";
    assert_eq!(fault(START, &choices(1), key), Fault::TooFew { least: 2 });
    assert_eq!(fault(START, &choices(33), key), Fault::TooMany { most: 32 });
    let value = "value = \"stopped\"";
    assert_eq!(
        fault(value, "value = \"queue\"", "setting[2].choices[2].value"),
        Fault::Repeated
    );
    rule(value, "value = \"Stopped\"", "setting[2].choices[2].value");
    rule(
        "default = \"queue\"",
        "default = \"later\"",
        "setting[2].default",
    );
}

#[test]
fn settings_and_commands_have_names_of_their_own_and_a_most() {
    for (from, key) in [
        ("\"client-secret\"", "setting[1].key"),
        ("\"play\"", "command[1].name"),
    ] {
        changed(from, &format!("\"{}\"", "a".repeat(32))).expect("the longest");
        let long = format!("\"{}\"", "a".repeat(33));
        assert_eq!(fault(from, &long, key), Fault::TooLong { most: 32 });
        rule(from, "\"Play\"", key);
        rule(from, "\"/play\"", key);
        rule(from, "\"\"", key);
    }
    assert_eq!(
        fault(
            "key = \"start\"",
            "key = \"client-secret\"",
            "setting[2].key"
        ),
        Fault::Repeated
    );
    assert_eq!(
        fault(COMMAND, &COMMAND.repeat(2), "command[2].name"),
        Fault::Repeated
    );

    let more = |count: usize, entry: fn(usize) -> String| {
        format!("{COMMAND}{}", (0..count).map(entry).collect::<String>())
    };
    let command = |index| format!("[[command]]\nname = \"c{index}\"\nsummary = \"command-play\"\n");
    changed(COMMAND, &more(15, command)).expect("sixteen commands");
    assert_eq!(
        fault(COMMAND, &more(16, command), "command"),
        Fault::TooMany { most: 16 }
    );
    let toggle = |index| {
        format!("[[setting]]\nkey = \"s{index}\"\nkind = \"toggle\"\nlabel = \"setting-start\"\n")
    };
    changed(COMMAND, &more(30, toggle)).expect("thirty-two settings");
    assert_eq!(
        fault(COMMAND, &more(31, toggle), "setting"),
        Fault::TooMany { most: 32 }
    );
}
