//! That the package says what the code means. `parties-pack` checks the rest.

use parties_plugin::server::Value;

use super::pages::all_texts;
use crate::settings::Settings;

const MANIFEST: &str = include_str!("../../package/plugin.toml");
const ENGLISH: &str = include_str!("../../package/l10n/en.ftl");

/// What stands behind a key in a part of the manifest.
fn value<'a>(part: &'a str, key: &str) -> Option<&'a str> {
    let lines = part.lines().filter_map(|line| line.split_once(" = "));
    let mut found = lines.filter(|(name, _)| *name == key);
    found.next().map(|(_, value)| value.trim_matches('"'))
}

fn setting(key: &str) -> &'static str {
    let mut settings = MANIFEST.split("[[setting]]").skip(1);
    let found = settings.find(|part| value(part, "key") == Some(key));
    found.unwrap_or_else(|| panic!("no setting {key}"))
}

/// As the server answers when the owner of the party set nothing.
fn usual(key: &str) -> Option<Value> {
    let part = setting(key);
    let default = value(part, "default").expect("a default");
    Some(match value(part, "kind") {
        Some("number") => Value::Number(default.parse().expect("a number")),
        Some("toggle") => Value::Toggle(default == "true"),
        Some("choice") => Value::Choice(default.to_owned()),
        other => panic!("{other:?}"),
    })
}

/// A text nobody says is one somebody translates for nothing. The other way
/// round, a page that says what there is no text for does not pass its tests.
#[test]
fn every_text_is_said() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut said = MANIFEST.to_owned();
    for folder in [source.clone(), source.join("page")] {
        for file in std::fs::read_dir(folder).expect("the sources") {
            let file = file.expect("a file").path();
            if file.is_file() {
                said += &std::fs::read_to_string(file).expect("a source");
            }
        }
    }
    for id in all_texts() {
        // The next hand is said of in the same words with one more sentence.
        let id = match id.as_str() {
            "won-with-next" | "all-folded-next" => id.trim_end_matches("-next"),
            id => id,
        };
        let is_card = id.strip_prefix("card-").is_some_and(|card| card.len() == 2);
        // These are parts of "hand".
        let is_rank = ["rank-high", "ranks-high", "ranks-low"].contains(&id);
        let quoted = format!("\"{id}\"");
        assert!(
            is_card || is_rank || said.contains(&quoted),
            "nobody says {id}"
        );
    }
}

#[test]
fn the_defaults_are_those_of_the_code() {
    assert_eq!(Settings::read(usual), Settings::default());
}

/// A bound that the manifest allows and the code does not would be brought
/// within the code's without a word.
#[test]
fn every_value_of_the_settings_counts() {
    let with = |key: &'static str, value: Value| {
        Settings::read(move |asked| {
            if asked == key {
                Some(value.clone())
            } else {
                usual(asked)
            }
        })
    };
    for end in ["least", "most"] {
        let bound = |key| -> f64 {
            let bound = value(setting(key), end).expect("a bound");
            bound.parse().expect("a number")
        };
        let stack = bound("stack");
        assert_eq!(with("stack", Value::Number(stack)).stack as f64, stack);
        let time = bound("time-to-act");
        let read = with("time-to-act", Value::Number(time)).act_ms;
        assert_eq!(read as f64, time * 1_000.0);
    }
    for key in ["blinds", "blinds-grow"] {
        let choices = setting(key).split("value = \"").skip(1);
        let choices: Vec<_> = choices.filter_map(|rest| rest.split('"').next()).collect();
        assert!(choices.len() > 3);
        let mut read: Vec<_> = choices
            .iter()
            .map(|choice| with(key, Value::Choice((*choice).to_owned())))
            .collect();
        read.dedup();
        assert_eq!(read.len(), choices.len(), "{choices:?}");
    }
}

/// Nobody else looks whether the message the code names is there.
#[test]
fn the_texts_of_the_server_part_are_there() {
    for (id, arguments) in [
        ("line-to-play", &["players", "next"][..]),
        ("line-between", &["players"]),
        ("line-waiting", &[]),
        ("line-empty", &[]),
    ] {
        let text = value(ENGLISH, id).unwrap_or_else(|| panic!("no text {id}"));
        assert_eq!(text.matches('$').count(), arguments.len());
        for argument in arguments {
            assert!(text.contains(&format!("${argument} ")), "{text}");
        }
    }
}
