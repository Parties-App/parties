//! Texts of a plugin that are made to look like something else.

use parties_proto::v2::PluginState;

use super::*;
use crate::live::testing::plugins::ability;

/// Characters that turn the text around them, ones that nobody sees, a line
/// break and a byte that is no text.
const TRICKS: &str = "\u{202e}\u{2066}\u{200b}\u{feff}\n\0";

/// Those of them that do harm in a sentence. Emoji and scripts are written
/// with marks nobody sees, so a sentence keeps the others.
const HARM: &str = "\u{202e}\u{2066}\n\0";

fn is_plain(text: &str) -> bool {
    let tricks = HARM.chars().any(|trick| text.contains(trick));
    !tricks && !text.is_empty()
}

#[test]
fn nothing_of_a_plugin_changes_how_the_page_is_read() {
    let trick = |text: &str| format!("{TRICKS}{text}{TRICKS}");
    let (row, detail) = owner(|info| {
        info.name = trick("Music");
        info.summary = trick("Plays a round.");
        info.publisher = trick("Harbour Works");
        info.version = trick("1.2.0");
        info.notice = trick("Read this.");
        info.state = PluginState::Failed as i32;
        info.retry_in_ms = 90_000;
        let unknown = v2::PluginAbilityKind::Unspecified;
        info.abilities = vec![ability(unknown, &trick("mind-read"), true)];
    });
    assert_eq!(
        (row.name.as_str(), detail.name.as_str()),
        ("Music", "Music")
    );
    let abilities = detail.abilities.expect("the package was read");
    let notices = detail.notices.iter();
    let mut texts: Vec<&str> = notices.map(|notice| notice.text.as_str()).collect();
    texts.extend([
        detail.summary.as_str(),
        detail.version.as_str(),
        abilities[0].what.as_str(),
    ]);
    for text in texts {
        assert!(is_plain(text), "{text:?}");
    }
    assert!(abilities[0].what.contains("mind-read"));
}

/// A name that nobody can see is none: the id stands in its place.
#[test]
fn a_name_that_nobody_sees_is_no_name() {
    let (row, _) = owner(|info| info.name = TRICKS.to_owned());
    assert_eq!(row.name, MUSIC);
}

/// Words that nobody can see are none: no block stands there with nothing in
/// it.
#[test]
fn a_word_that_nobody_sees_is_not_said() {
    let (_, detail) = owner(|info| {
        info.notice = TRICKS.to_owned();
        info.summary = TRICKS.to_owned();
    });
    assert_eq!(detail.notices, []);
    assert_eq!(detail.summary, "");
    assert_eq!(detail.version, "Version 1.2.0, made by Harbour Works.");
}
