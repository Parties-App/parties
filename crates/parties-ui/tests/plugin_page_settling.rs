//! What a person left in a control and the page does not say gives way to the page
//! in the end, but for letters, which no page takes away because it is slow or
//! because nobody heard of them. It goes by the clock of the window, whether the
//! page came again or not. Nobody answers in these tests unless they show a page.

mod common;

use common::{
    page::PageHarness,
    page_controls::{PHRASE, entered, moved, toggled, typed},
};
use lurq::app::events::ImeEvent;
use parties_plugin_api::page::{Element, TextRole};
use parties_ui::fixtures::plugin_pages::Thing;

const PLACES: [f32; 3] = [0.0, 100.0, 50.0];

fn field(value: &str) -> Thing {
    Thing::column("root").holding([Thing::field("it", "Search", value)])
}

fn slider(value: f32) -> Thing {
    Thing::column("root").holding([Thing::slider("it", "How loud", value, PLACES)])
}

fn switches(count: usize) -> Thing {
    let all = (0..count).map(|at| Thing::toggle(format!("switch {at}"), "", false));
    Thing::column("root").holding(all)
}

fn in_field(value: &str) -> PageHarness {
    let mut harness = PageHarness::new(field(value));
    harness.click("it");
    harness
}

fn compose(harness: &mut PageHarness, text: &str) {
    harness.tree.ime(ImeEvent::Preedit {
        text: text.to_owned(),
        cursor: Some((text.len(), text.len())),
    });
    harness.pass();
}

/// So long the knob of a switch is on its way at most.
const BLENDS: u64 = 500;

/// Nothing of the page is drawn any more, however long it is there.
fn assert_at_rest(harness: &mut PageHarness) {
    let drawn = harness.drawn(|harness| {
        for _ in 0..10 {
            harness.advance_window(7_000);
        }
    });
    assert_eq!(drawn, 0);
}

/// "cat" is an echo of the letters before "cats", and "cats" is the word of the
/// page: it is not to be told from an echo until nothing can be one any more.
#[test]
fn a_word_of_the_page_that_was_taken_for_an_echo_is_there_in_the_end() {
    let mut harness = in_field("");
    harness.types("cats");
    harness.key("Backspace");
    harness.show(field("cat"));
    harness.advance_window(1_000);
    harness.show(field("cats"));
    harness.advance_window(3_999);
    assert_eq!(harness.written("it"), "cat");
    harness.advance_window(1);
    assert_eq!(harness.written("it"), "cats");
    assert_at_rest(&mut harness);
    // Nothing of that is told: nobody wrote it.
    assert_eq!(harness.acted().last(), Some(&typed("it", "cat")));
}

#[test]
fn whoever_goes_on_writing_keeps_it_until_the_page_is_there_again() {
    let mut harness = in_field("");
    harness.types("cats");
    harness.key("Backspace");
    harness.show(field("cat"));
    harness.show(field("cats"));
    harness.advance_window(4_000);
    harness.types("!");
    harness.advance_window(60_000);
    assert_eq!(harness.written("it"), "cat!");
    harness.show(field("cat!"));
    harness.advance_window(4_000);
    // It changes its mind, and that is no letter somebody wrote.
    harness.show(field("Cat!"));
    assert_eq!(harness.written("it"), "Cat!");
}

/// Each letter comes back so late that nothing was written for longer than any
/// time there is, and the next one later still.
#[test]
fn a_page_that_is_far_behind_takes_no_letter_away() {
    let mut harness = in_field("");
    for letter in ["h", "e", "l", "l", "o"] {
        harness.types(letter);
        harness.advance_window(200);
    }
    for late in ["", "h", "he", "hel", "hell", "hello"] {
        harness.advance_window(6_000);
        harness.show(field(late));
        assert_eq!(harness.written("it"), "hello");
    }
    assert_at_rest(&mut harness);
    assert_eq!(harness.written("it"), "hello");
}

#[test]
fn a_page_that_repeats_only_what_was_entered_takes_nothing_written_since() {
    let mut harness = in_field("");
    harness.types("one");
    harness.key("Enter");
    harness.types(" two");
    harness.show(field("one"));
    harness.advance_window(60_000);
    assert_eq!(harness.written("it"), "one two");
    harness.key("Enter");
    harness.advance_window(60_000);
    assert_eq!(harness.written("it"), "one two");
    harness.show(field("one two"));
    harness.show(field(""));
    assert_eq!(harness.written("it"), "");
}

#[test]
fn a_recovery_phrase_outlasts_a_page_that_is_behind_and_so_does_its_note() {
    let notes = |harness: &mut PageHarness| {
        let read = harness.read();
        read.iter().any(|read| read.contains("recovery phrase"))
    };
    let mut harness = in_field("");
    harness.types("ab");
    harness.pastes(&format!(" {PHRASE}"));
    let written = format!("ab {PHRASE}");
    assert!(notes(&mut harness));
    for late in ["a", "ab"] {
        harness.show(field(late));
        harness.advance_window(60_000);
        assert_eq!(harness.written("it"), written);
        assert!(notes(&mut harness));
    }
    // A word of the page's own is there at once, and then there is nothing to say.
    harness.show(field("other"));
    assert_eq!(harness.written("it"), "other");
    assert!(!notes(&mut harness));
}

/// The client part heard no more than the page takes now, and repeats that.
#[test]
fn what_is_longer_than_the_page_takes_by_now_stays() {
    let takes_three = |value: &str| {
        let field = Thing::field("it", "Search", value).changed(|element| {
            if let Element::TextField(field) = element {
                field.most = 3;
            }
        });
        Thing::column("root").holding([field])
    };
    let mut harness = in_field("");
    harness.types("abcdef");
    harness.show(takes_three(""));
    harness.acted();
    harness.key("Backspace");
    assert_eq!(harness.acted(), [typed("it", "abc")]);
    harness.show(takes_three("abc"));
    assert_eq!(harness.written("it"), "abcde");
    harness.advance_window(60_000);
    assert_eq!(harness.written("it"), "abcde");
}

#[test]
fn a_slider_ends_where_the_page_has_it() {
    let mut harness = PageHarness::new(slider(50.0));
    harness.key("Tab");
    harness.key("ArrowRight");
    harness.key("ArrowLeft");
    harness.show(slider(100.0));
    harness.advance_window(999);
    assert_eq!(harness.stands("it"), 0.5);
    harness.advance_window(1);
    assert_eq!(harness.stands("it"), 1.0);
    assert_at_rest(&mut harness);
    // Nobody pulls it out of a hand, and the time begins once that lets go.
    harness.grips("it", 1.0);
    harness.drags("it", 0.0);
    harness.drags("it", 0.5);
    harness.show(slider(0.0));
    harness.advance_window(20_000);
    assert_eq!(harness.stands("it"), 0.5);
    harness.drops("it", 0.5);
    harness.advance_window(999);
    assert_eq!(harness.stands("it"), 0.5);
    harness.advance_window(1);
    assert_eq!(harness.stands("it"), 0.0);
}

#[test]
fn a_slider_nobody_answers_goes_back() {
    let mut harness = PageHarness::new(slider(50.0));
    harness.key("Tab");
    harness.key("ArrowRight");
    harness.advance_window(3_000);
    harness.key("ArrowLeft");
    harness.key("ArrowLeft");
    let acts = [100.0, 50.0, 0.0].map(|value| moved("it", value));
    assert_eq!(harness.acted(), acts);
    harness.advance_window(4_999);
    assert_eq!(harness.stands("it"), 0.0);
    harness.advance_window(1);
    assert_eq!(harness.stands("it"), 0.5);
    assert_at_rest(&mut harness);
}

/// It is out of the hand then, and the hand that lets go of it later does nothing.
#[test]
fn a_slider_turned_off_in_the_middle_of_a_drag_ends_where_the_page_has_it() {
    let slider = |value: f32, enabled: bool| {
        let slider = Thing::slider("it", "How loud", value, [0.0, 100.0, 25.0]);
        let slider = slider.changed(|element| {
            if let Element::Slider(slider) = element {
                slider.enabled = enabled;
            }
        });
        Thing::column("root").holding([slider])
    };
    // What the page said before, and an echo of a place on the way.
    for (says, after_ms) in [(50.0, 5_000), (75.0, 1_000)] {
        let mut harness = PageHarness::new(slider(50.0, true));
        harness.grips("it", 0.5);
        harness.drags("it", 0.75);
        harness.drags("it", 1.0);
        harness.show(slider(says, false));
        harness.drops("it", 1.0);
        harness.advance_window(after_ms - 1);
        assert_eq!(harness.stands("it"), 1.0);
        harness.advance_window(1);
        assert_eq!(harness.stands("it"), says / 100.0);
        assert_at_rest(&mut harness);
    }
}

#[test]
fn a_switch_nobody_answers_goes_back_and_not_before_a_slow_server_can_have_answered() {
    let mut harness = PageHarness::new(switches(1));
    let key = "switch 0";
    harness.click(key);
    harness.advance_window(4_999);
    assert!(harness.is_on(key));
    harness.advance_window(1);
    harness.advance_window(BLENDS);
    assert!(!harness.is_on(key));
    assert_eq!(harness.acted(), [toggled(key, true)]);
    assert_at_rest(&mut harness);
    // Once the page said the same there is nothing to go back to.
    harness.click(key);
    harness.show(Thing::column("root").holding([Thing::toggle(key, "", true)]));
    harness.advance_window(6_000);
    assert!(harness.is_on(key));
    // Nor where the person turned it back.
    harness.click(key);
    harness.click(key);
    harness.advance_window(1_000);
    assert_at_rest(&mut harness);
}

#[test]
fn after_enter_a_field_is_as_the_page_has_it_also_when_no_page_comes() {
    let mut harness = in_field("");
    harness.types("hi");
    harness.advance_window(60_000);
    // The page never repeats what is written, and that takes nothing away.
    assert_eq!(harness.written("it"), "hi");
    harness.acted();
    harness.key("Enter");
    assert_eq!(harness.acted(), [entered("it", "hi")]);
    harness.advance_window(999);
    assert_eq!(harness.written("it"), "hi");
    harness.advance_window(1);
    assert_eq!(harness.written("it"), "");
    assert_eq!(harness.acted(), []);
    assert_at_rest(&mut harness);
    // Who writes on after Enter keeps that.
    harness.types("one");
    harness.key("Enter");
    harness.types("s");
    harness.advance_window(60_000);
    assert_eq!(harness.written("it"), "ones");
}

/// A page that repeats what is written and is at the letter before is about to
/// empty the field.
#[test]
fn after_enter_a_page_that_is_behind_does_not_bring_back_what_it_heard_before() {
    let mut harness = in_field("");
    harness.types("hi");
    harness.show(field("h"));
    harness.key("Enter");
    harness.advance_window(60_000);
    assert_eq!(harness.written("it"), "hi");
    harness.show(field(""));
    assert_eq!(harness.written("it"), "");
}

/// The page was empty last because the person had emptied it. It has the text and
/// empties itself again between two pages, so no other page comes.
#[test]
fn after_enter_a_field_the_person_had_emptied_before_is_emptied_too() {
    let mut harness = in_field("");
    harness.types("a");
    harness.show(field("a"));
    harness.key("Backspace");
    harness.show(field(""));
    harness.types("b");
    harness.advance_window(60_000);
    assert_eq!(harness.written("it"), "b");
    harness.key("Enter");
    harness.advance_window(999);
    assert_eq!(harness.written("it"), "b");
    harness.advance_window(1);
    assert_eq!(harness.written("it"), "");
    assert_at_rest(&mut harness);
}

/// After Enter it is the page's own word once more, and it is there already.
#[test]
fn what_stands_there_is_not_put_in_again_over_a_letter() {
    let page = |count: &str| {
        let said = Thing::line("said", TextRole::Body, count);
        Thing::column("root").holding([Thing::field("it", "Search", "Dog"), said])
    };
    let mut harness = PageHarness::new(page("0"));
    harness.click("it");
    harness.key("End");
    harness.key("Enter");
    harness.put(page("1"));
    harness.stroke("s");
    harness.pass();
    assert_eq!(harness.written("it"), "Dogs");
}

/// Nobody hears what is done to a page that is not live, or when too much waits for
/// the plugin already.
#[test]
fn an_enter_that_nobody_heard_empties_nothing_and_can_be_done_again() {
    let page = |count: &str| {
        let said = Thing::line("said", TextRole::Body, count);
        Thing::column("root").holding([Thing::field("it", "Search", ""), said])
    };
    let mut harness = PageHarness::new(page("0"));
    harness.click("it");
    harness.types("hi");
    harness.acted();
    harness.heard_by(|_| false);
    harness.key("Enter");
    assert_eq!(harness.acted(), [entered("it", "hi")]);
    harness.advance_window(60_000);
    // Nor does a page that has the field empty as ever take it for the answer.
    harness.show(page("1"));
    assert_eq!(harness.written("it"), "hi");
    assert_at_rest(&mut harness);
    harness.heard_by(|_| true);
    harness.key("Enter");
    assert_eq!(harness.acted(), [entered("it", "hi")]);
    harness.advance_window(999);
    assert_eq!(harness.written("it"), "hi");
    harness.advance_window(1);
    assert_eq!(harness.written("it"), "");
}

#[test]
fn a_field_waits_for_whoever_composes_in_it() {
    let mut harness = in_field("");
    harness.types("a");
    harness.key("Enter");
    compose(&mut harness, "ni");
    for _ in 0..10 {
        harness.advance_window(1_000);
    }
    assert_eq!(harness.written("it"), "a");
    assert_eq!(harness.composed("it").as_deref(), Some("ni"));
    // Nothing came of it.
    compose(&mut harness, "");
    harness.advance_window(1_000);
    assert_eq!(harness.written("it"), "");
    // Here something does, and that is writing on.
    harness.types("a");
    harness.key("Enter");
    compose(&mut harness, "ni");
    harness.advance_window(1_000);
    compose(&mut harness, "");
    harness.tree.ime(ImeEvent::Commit("\u{4f60}".to_owned()));
    harness.pass();
    harness.advance_window(10_000);
    assert_eq!(harness.written("it"), "a\u{4f60}");
}

#[test]
fn a_page_nobody_sees_settles_when_it_is_seen() {
    let mut harness = PageHarness::new(slider(50.0));
    harness.key("Tab");
    harness.key("ArrowRight");
    harness.board.set_seen(false);
    assert_at_rest(&mut harness);
    assert_eq!(harness.stands("it"), 1.0);
    harness.board.set_seen(true);
    harness.pass();
    assert_eq!(harness.stands("it"), 0.5);
}

/// A few have themselves drawn, each alone. Many are one.
#[test]
fn many_of_them_settle_as_one() {
    for (count, at_most) in [(3, 3), (100, 4)] {
        let mut harness = PageHarness::new(switches(count));
        harness.key("Tab");
        for _ in 0..count {
            harness.stroke("Enter");
            harness.key("Tab");
        }
        assert_eq!(harness.acted().len(), count);
        harness.advance_window(4_000);
        let drawn = harness.renders(|harness| harness.advance_window(1_000));
        let by_themselves = drawn.iter().filter(|render| render.is_by_itself);
        let by_themselves = by_themselves.count();
        assert!((1..=at_most).contains(&by_themselves), "{by_themselves}");
        harness.advance_window(BLENDS);
        assert_at_rest(&mut harness);
        // All of them are off: the last one, which has the keyboard, and the first.
        harness.acted();
        harness
            .tree
            .key_down("Tab".to_owned(), "Tab".to_owned(), true, false, false);
        harness.key("Enter");
        assert_eq!(
            harness.acted(),
            [toggled(&format!("switch {}", count - 1), true)]
        );
        assert!(!harness.is_on("switch 0"));
    }
}
