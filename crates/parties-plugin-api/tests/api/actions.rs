//! What a person can have done on a page.

use parties_plugin_api::limits::{MAX_FIELD_CHARS, MAX_PAGE_KEY_LEN};
use parties_plugin_api::page::Action;

#[test]
fn an_action_is_one_a_person_can_do() {
    let key = |len: usize| "k".repeat(len);
    assert!(Action::Pressed(key(MAX_PAGE_KEY_LEN)).is_possible());
    assert!(!Action::Pressed(key(MAX_PAGE_KEY_LEN + 1)).is_possible());
    assert!(!Action::Pressed(key(0)).is_possible());
    assert!(!Action::Pressed("a\u{202e}".to_owned()).is_possible());
    let most = usize::from(MAX_FIELD_CHARS);
    for make in [Action::Typed, Action::Entered] {
        assert!(make(key(1), "ї".repeat(most)).is_possible());
        assert!(!make(key(1), "ї".repeat(most + 1)).is_possible());
        // A person can write or paste whatever they like.
        for text in ["", "👨\u{200d}👩", "a\nb", "a\u{202e}b"] {
            assert!(make(key(1), text.to_owned()).is_possible(), "{text:?}");
        }
    }
    assert!(Action::Moved(key(1), 1.0).is_possible());
    assert!(!Action::Moved(key(1), f32::NAN).is_possible());
}

#[test]
fn only_the_last_value_of_a_field_and_of_a_slider_counts() {
    let typed = |key: &str, text: &str| Action::Typed(key.to_owned(), text.to_owned());
    let entered = |text: &str| Action::Entered("a".to_owned(), text.to_owned());
    let toggled = |on: bool| Action::Toggled("a".to_owned(), on);
    let moved = |key: &str| Action::Moved(key.to_owned(), 1.0);
    let pressed = || Action::Pressed("a".to_owned());
    assert!(typed("a", "2").replaces(&typed("a", "1")));
    assert!(moved("a").replaces(&moved("a")));
    for (later, earlier) in [
        (typed("a", "2"), typed("b", "1")),
        (moved("a"), moved("b")),
        (moved("a"), typed("a", "1")),
        (pressed(), pressed()),
        (entered("2"), entered("1")),
        (entered("2"), typed("a", "1")),
        (toggled(false), toggled(true)),
    ] {
        assert!(!later.replaces(&earlier), "{later:?}");
    }
}
