//! Where the keyboard goes on a page, and where it goes on when what had it is
//! taken away.

mod common;

use common::page::PageHarness;
use parties_plugin_api::page::{Element, TextRole, Weight};
use parties_ui::fixtures::plugin_pages::Thing;

fn button(key: &str) -> Thing {
    Thing::button(key, Weight::Normal, key)
}

fn off(key: &str) -> Thing {
    button(key).changed(|element| {
        if let Element::Button(button) = element {
            button.enabled = false;
        }
    })
}

/// Rows of a list with a cross each, over the button "end".
fn list(rows: &[&str]) -> Thing {
    let rows = rows.iter().map(|key| {
        let label = Thing::line(format!("label {key}"), TextRole::Body, key);
        Thing::row(format!("row {key}")).holding([label, button(key)])
    });
    let list = Thing::column("list").holding(rows);
    Thing::column("root").holding([button("search"), list, button("end")])
}

/// The page after `before` once the keyboard was on `had`.
fn after(before: Thing, had: &str, after: Thing) -> Option<String> {
    let mut harness = PageHarness::new(before);
    for _ in 0..20 {
        if harness.focused().as_deref() == Some(had) {
            break;
        }
        harness.key("Tab");
    }
    assert_eq!(harness.focused().as_deref(), Some(had));
    harness.show(after);
    let focused = harness.focused();
    // And it goes on from there.
    harness.show_page(harness.page.clone());
    assert_eq!(harness.focused(), focused);
    focused
}

#[test]
fn what_is_gone_hands_the_focus_to_the_next_in_its_list() {
    let next = after(list(&["a", "b", "c"]), "b", list(&["a", "c"]));
    assert_eq!(next.as_deref(), Some("c"));
    // One that took its place at once is behind it as well.
    let next = after(list(&["a", "b", "c"]), "b", list(&["a", "new", "c"]));
    assert_eq!(next.as_deref(), Some("new"));
}

#[test]
fn the_last_one_hands_it_to_the_one_before_and_not_out_of_the_list() {
    let before = after(list(&["a", "b", "c"]), "c", list(&["a", "b"]));
    assert_eq!(before.as_deref(), Some("b"));
}

#[test]
fn with_nothing_left_there_the_page_has_it_and_tab_goes_on_in_it() {
    let mut harness = PageHarness::new(list(&["a"]));
    harness.key("Tab");
    harness.key("Tab");
    assert_eq!(harness.focused().as_deref(), Some("a"));
    harness.show(list(&[]));
    assert_eq!(harness.focused(), None);
    let page = harness.tree.focused_element().expect("the page has it");
    assert!(page.classes().any(|class| class == "plugin-page"));
    harness.key("Tab");
    assert_eq!(harness.focused().as_deref(), Some("search"));
}

#[test]
fn what_went_with_all_it_lay_in_hands_it_on_in_what_is_left() {
    let page = |with_list: bool| {
        let list = Thing::column("list").holding([button("a"), button("b")]);
        let list = with_list.then_some(list);
        Thing::column("root")
            .holding([button("search")])
            .holding(list)
            .holding([Thing::row("under").holding([button("end")])])
    };
    let next = after(page(true), "a", page(false));
    assert_eq!(next.as_deref(), Some("end"));
}

#[test]
fn what_cannot_be_used_any_more_hands_it_on() {
    let page = |second| Thing::row("root").holding([button("a"), second, off("c"), button("d")]);
    let next = after(page(button("b")), "b", page(off("b")));
    assert_eq!(next.as_deref(), Some("d"));
}

#[test]
fn what_goes_to_another_place_takes_it_along() {
    let page = |first: &[&str], second: &[&str]| {
        let row =
            |key, buttons: &[&str]| Thing::row(key).holding(buttons.iter().map(|b| button(b)));
        Thing::column("root").holding([row("first", first), row("second", second)])
    };
    let next = after(page(&["a", "b"], &["c"]), "a", page(&["b"], &["c", "a"]));
    assert_eq!(next.as_deref(), Some("a"));
}

#[test]
fn a_page_takes_no_focus_it_does_not_have() {
    let mut harness = PageHarness::new(list(&["a", "b"]));
    harness.show(list(&["b"]));
    harness.show(list(&[]));
    assert!(harness.tree.focused_element().is_none());
    // Nor when it had it once, and it is elsewhere now.
    harness.show(list(&["a", "b"]));
    harness.key("Tab");
    harness.key("Tab");
    assert_eq!(harness.focused().as_deref(), Some("a"));
    let element = harness.tree.get_element_by_id_mut("page:a");
    element.expect("it is there").blur();
    harness.pass();
    harness.show(list(&["b"]));
    assert!(harness.tree.focused_element().is_none());
}

#[test]
fn two_pages_before_the_window_draws_hand_it_on_twice() {
    let mut harness = PageHarness::new(list(&["a", "b", "c"]));
    harness.key("Tab");
    harness.key("Tab");
    assert_eq!(harness.focused().as_deref(), Some("a"));
    harness.put(list(&["b", "c"]));
    harness.put(list(&["c"]));
    harness.pass();
    assert_eq!(harness.focused().as_deref(), Some("c"));
}
