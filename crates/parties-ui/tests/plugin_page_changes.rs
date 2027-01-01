//! A page that follows another: only what differs is drawn anew, and what the
//! person is doing on the page goes on.

mod common;

use common::page::{PageHarness, pressed};
use lurq::app::events::ScrollPhase;
use parties_plugin_api::page::{Align, Axis, Element, Length, TextRole, Weight};
use parties_ui::fixtures::plugin_pages::Thing;

/// Three buttons in a column that has another text over them each time.
fn buttons(round: u32, order: &[&str]) -> Thing {
    let title = Thing::line("title", TextRole::Heading, &format!("Round {round}"));
    let buttons = order.iter().map(|key| {
        let label = format!("{key} {round}");
        Thing::button(*key, Weight::Normal, &label).wide(200.0)
    });
    Thing::column("root").holding([title]).holding(buttons)
}

#[test]
fn what_is_done_on_a_page_goes_on_when_the_next_one_comes() {
    let mut harness = PageHarness::new(buttons(1, &["one", "two", "three"]));
    let title = harness.node("title");
    harness.key("Tab");
    harness.key("Tab");
    assert_eq!(harness.focused().as_deref(), Some("two"));
    let two = harness.node("two");
    harness.move_to("two");
    harness.advance(500);
    let hovered = harness.fill("two");
    assert_ne!(hovered, harness.fill("one"));
    harness.press("two");
    // Each time what is pressed is another text, and once others change places.
    harness.show(buttons(2, &["one", "two", "three"]));
    harness.show(buttons(3, &["three", "two", "one"]));
    assert_eq!(harness.node("two"), two);
    assert_eq!(harness.node("title"), title);
    assert_eq!(harness.fill("two"), hovered);
    assert_eq!(harness.focused().as_deref(), Some("two"));
    assert_eq!(harness.text("two"), "two 3");
    let at = harness.middle("two");
    harness.let_go(at);
    assert_eq!(harness.acted(), [pressed("two")]);
}

#[test]
fn a_press_on_a_symbol_alone_goes_on_as_well() {
    let page = |round: u32| {
        let sign = Thing::sign("skip", "skip", &format!("Skip {round}"));
        Thing::column("root").holding([sign])
    };
    let mut harness = PageHarness::new(page(1));
    harness.press("skip");
    harness.show(page(2));
    let at = harness.middle("skip");
    harness.let_go(at);
    assert_eq!(harness.acted(), [pressed("skip")]);
}

#[test]
fn a_list_stays_where_it_was_scrolled_to() {
    let page = |round: u32, first: u32| {
        let rows = (first..40).map(|at| {
            let label = format!("Row {at} of {round}");
            Thing::line(format!("row {at}"), TextRole::Body, &label).high(40.0)
        });
        let list = Thing::scroll("list").filling().reaching().holding(rows);
        Thing::column("root").filling().reaching().holding([list])
    };
    let mut harness = PageHarness::new(page(1, 0));
    let (x, y) = harness.middle("list");
    harness.tree.mouse_move(x, y);
    harness.tree.scroll(x, y, 0.0, -400.0, ScrollPhase::Scroll);
    harness.pass();
    let was = harness.bounds("row 20");
    let start = harness.bounds("list")[1] + 20.0 * 40.0;
    assert!(was[1] < start, "nothing scrolled: {was:?}");
    harness.show(page(2, 0));
    assert_eq!(harness.bounds("row 20")[1], was[1]);
    assert_eq!(harness.text("row 20"), "Row 20 of 2");
}

#[test]
fn only_what_differs_is_drawn_anew() {
    let page = |changed: &str| {
        let rows = (0..50).map(|at| {
            let label = if at == 7 { changed } else { "as it was" };
            let text = Thing::line(format!("text {at}"), TextRole::Body, label);
            Thing::row(format!("row {at}")).holding([text])
        });
        Thing::column("root").holding(rows)
    };
    let mut harness = PageHarness::new(page("one"));
    let two = page("two").page();
    assert_eq!(harness.drawn(|harness| harness.show_page(two)), 1);
    assert_eq!(harness.text("text 7"), "two");
    // What is as large as before asks nothing of what holds it; what is not,
    // does.
    let wide = page("two").styled(|style| style.width = Length::Pixels(300.0));
    assert_eq!(harness.drawn(|harness| harness.show(wide)), 1);
}

#[test]
fn what_a_key_names_can_become_something_else() {
    let mut harness = PageHarness::new(Thing::column("root").holding([Thing::line(
        "it",
        TextRole::Body,
        "words",
    )]));
    assert_eq!(harness.text("it"), "words");
    harness.show(Thing::column("root").holding([Thing::button("it", Weight::Normal, "a button")]));
    harness.click("it");
    assert_eq!(harness.acted(), [pressed("it")]);
    let row = Thing::row("it").holding([Thing::line("in", TextRole::Body, "within")]);
    harness.show(Thing::column("root").holding([row]));
    assert_eq!(harness.text("it"), "within");
    harness.show(Thing::row("another"));
    assert!(!harness.exists("it") && !harness.exists("root") && harness.exists("another"));
}

#[test]
fn a_press_counts_for_what_the_page_has_when_it_ends() {
    let page = |enabled: bool| {
        let button = Thing::button("it", Weight::Normal, "Call").changed(|element| {
            if let Element::Button(button) = element {
                button.enabled = enabled;
            }
        });
        Thing::column("root").holding([button])
    };
    let mut harness = PageHarness::new(page(true));
    harness.press("it");
    harness.show(page(false));
    let at = harness.middle("it");
    harness.let_go(at);
    assert_eq!(harness.acted(), []);
}

#[test]
fn a_key_that_went_and_came_back_before_anything_was_drawn_is_drawn_as_it_is_now() {
    let page = |text: Option<&str>| {
        let line = |text| Thing::line("it", TextRole::Body, text);
        Thing::column("root").holding(text.map(line))
    };
    let mut harness = PageHarness::new(page(Some("one")));
    harness.put(page(None));
    harness.put(page(Some("two")));
    harness.pass();
    assert_eq!(harness.text("it"), "two");
    // And it hears of the next page as well.
    harness.show(page(Some("three")));
    assert_eq!(harness.text("it"), "three");
}

/// A button that is hovered, pressed and focused, and a list that is scrolled,
/// with what comes and goes before and after them. While that is there, both of
/// it and the button `ask` for something else than before.
fn beside(
    (align, axis): (Align, Axis),
    beside: impl Fn(&str) -> Thing,
    ask: impl Fn(Thing) -> Thing,
    is_there: bool,
) -> Thing {
    let root = match axis {
        Axis::Horizontal => Thing::row("root"),
        Axis::Vertical => Thing::column("root"),
    };
    let root = root.sized(700.0, 500.0).styled(|style| style.align = align);
    let rows = (0..40).map(|at| {
        let text = format!("Row {at}");
        Thing::line(format!("row {at}"), TextRole::Body, &text).high(40.0)
    });
    let list = Thing::scroll("list").sized(100.0, 100.0).holding(rows);
    let button = |label| Thing::button("it", Weight::Normal, label);
    root.holding(if is_there {
        let [before, after] = ["before", "after"].map(|key| ask(beside(key)));
        vec![before, ask(button("with it")), list, after]
    } else {
        vec![button("without"), list]
    })
}

#[test]
fn whatever_comes_or_goes_beside_it_what_is_used_is_the_same() {
    let share = |thing: Thing| {
        thing.styled(|style| {
            style.width = Length::Share(1.0);
            style.height = Length::Share(1.0);
        })
    };
    type Made = fn(&str) -> Thing;
    let kinds: [(&str, Made); 3] = [
        ("a divider", |key| Thing::new(key, Element::Divider)),
        ("a text", |key| Thing::line(key, TextRole::Body, "text")),
        ("a block", |key| Thing::row(key)),
    ];
    for align in [Align::Start, Align::Center, Align::End, Align::Stretch] {
        for axis in [Axis::Horizontal, Axis::Vertical] {
            for (what, kind) in kinds {
                let what = format!("{what}, {align:?} {axis:?}");
                let stands = (align, axis);
                keeps_all(&what, |is_there| beside(stands, kind, |it| it, is_there));
                keeps_all(&what, |is_there| beside(stands, kind, share, is_there));
            }
        }
    }
}

/// How a line aligns what is in it can be another with each page.
#[test]
fn however_its_line_aligns_it_what_is_used_is_the_same() {
    let text = |key: &str| Thing::line(key, TextRole::Body, "text");
    let others = [Align::Center, Align::End, Align::Stretch];
    for axis in [Axis::Horizontal, Axis::Vertical] {
        for other in others {
            let page = |is_other| {
                let align = if is_other { other } else { Align::Start };
                beside((align, axis), text, |it| it, true)
            };
            keeps_all(&format!("{other:?} {axis:?}"), page);
        }
    }
}

fn keeps_all(what: &str, page: impl Fn(bool) -> Thing) {
    let mut harness = PageHarness::new(page(false));
    let (x, y) = harness.middle("list");
    harness.tree.mouse_move(x, y);
    harness.tree.scroll(x, y, 0.0, -400.0, ScrollPhase::Scroll);
    harness.pass();
    harness.key("Tab");
    assert_eq!(harness.focused().as_deref(), Some("it"), "{what}");
    harness.advance(500);
    let at_rest = harness.fill("it");
    let scrolled =
        |harness: &mut PageHarness| harness.bounds("row 20")[1] - harness.bounds("list")[1];
    let (is, was_at) = (harness.node("it"), scrolled(&mut harness));
    assert_eq!(was_at, 400.0, "{what}");
    harness.press("it");
    harness.advance(500);
    let hovered = harness.fill("it");
    assert_ne!(hovered, at_rest);
    for is_there in [true, false, true] {
        harness.show(page(is_there));
        assert_eq!(harness.node("it"), is, "{what}");
        assert_eq!(harness.focused().as_deref(), Some("it"), "{what}");
        assert_eq!(scrolled(&mut harness), was_at, "{what}");
    }
    // The pointer did not move, and what is under it may have.
    let at = harness.middle("it");
    harness.tree.mouse_move(at.0, at.1);
    harness.pass();
    assert_eq!(harness.fill("it"), hovered, "{what}");
    harness.let_go(at);
    assert_eq!(harness.acted(), [pressed("it")], "{what}");
}
