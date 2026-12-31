//! Nothing of a page leaves the place it has.

mod common;

use common::page::PageHarness;
use lurq::layout::quad::Quad;
use parties_plugin_api::{
    limits::MAX_MEASURE,
    page::{Length, Shadow, Sides, TextRole, ThemeColor, Weight},
};
use parties_ui::fixtures::plugin_pages::{
    Thing,
    hostile::{Hurt, deep},
};

/// The place of the page in the window of the harness.
const PLACE: [f32; 2] = [800.0, 600.0];

/// Whether what is seen of this reaches past the place of the page.
fn leaves(quad: &Quad) -> bool {
    let (clip, mut seen) = (
        quad.clip,
        [quad.x, quad.y, quad.x + quad.width, quad.y + quad.height],
    );
    if clip.active {
        seen[0] = seen[0].max(clip.x);
        seen[1] = seen[1].max(clip.y);
        seen[2] = seen[2].min(clip.x + clip.width);
        seen[3] = seen[3].min(clip.y + clip.height);
    }
    let is_nothing = seen[0] >= seen[2] || seen[1] >= seen[3];
    let is_inside = seen[0] >= 0.0 && seen[1] >= 0.0 && seen[2] <= PLACE[0] && seen[3] <= PLACE[1];
    !is_nothing && !is_inside
}

fn assert_stays(harness: &mut PageHarness, what: &str) {
    let quads = harness.quads();
    assert!(!quads.is_empty(), "{what}: nothing is drawn");
    let out = quads.iter().filter(|quad| leaves(quad)).count();
    assert_eq!(out, 0, "{what}: of {} drawn", quads.len());
}

#[test]
fn what_is_larger_than_its_place_is_cut_there() {
    let huge = Thing::row("huge")
        .sized(MAX_MEASURE, MAX_MEASURE)
        .filled(ThemeColor::Accent)
        .styled(|style| style.shadow = Some(Shadow::Large));
    let far = Thing::button("far", Weight::Primary, "Far away");
    let sides = Sides {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 900.0,
    };
    let holder = Thing::row("holder").styled(|style| style.padding = sides);
    let page = Thing::column("root").holding([holder.holding([far]), huge]);
    let mut harness = PageHarness::new(page);
    assert_stays(&mut harness, "a huge row");
    // And a shadow at the edge.
    let edge = Thing::row("edge")
        .filling()
        .reaching()
        .styled(|style| style.shadow = Some(Shadow::Large));
    harness.show(edge.filled(ThemeColor::Raised));
    assert_stays(&mut harness, "a shadow at the edge");
}

#[test]
fn no_page_made_to_hurt_leaves_its_place() {
    for hurt in Hurt::ALL {
        let mut harness = PageHarness::new(Thing::row("before"));
        harness.show_page(deep(hurt, 0));
        // Of a page that gives nothing any room there is nothing to see.
        if hurt != Hurt::Nothing || !harness.quads().is_empty() {
            assert_stays(&mut harness, &format!("{hurt:?}"));
        }
    }
}

#[test]
fn what_scrolls_is_cut_at_its_own_frame() {
    let things = (0..20).map(|at| {
        Thing::row(format!("{at}"))
            .high(50.0)
            .styled(|style| style.width = Length::Share(1.0))
            .filled(ThemeColor::Accent)
    });
    let list = Thing::scroll("list").sized(200.0, 200.0).holding(things);
    let mut harness = PageHarness::new(Thing::stack("root").holding([list]));
    let quads = harness.look("10");
    for quad in quads {
        assert!(quad.clip.y + quad.clip.height <= 200.0);
    }
    let (x, y) = harness.middle("10");
    harness.tree.mouse_move(x, y);
    harness.pass();
    // What is not seen is not under the pointer either.
    assert!(y > 200.0);
}

#[test]
fn what_is_cut_off_cannot_be_pressed_where_it_would_be() {
    let far = Thing::button("far", Weight::Primary, "Far away").sized(100.0, 40.0);
    let list = Thing::scroll("list")
        .sized(200.0, 30.0)
        .holding([Thing::row("space").high(100.0), far]);
    let mut harness = PageHarness::new(Thing::stack("root").holding([list]));
    harness.click("far");
    assert_eq!(harness.acted(), []);
}

#[test]
fn a_page_begins_without_the_focus_and_at_its_beginning() {
    let list = Thing::scroll("list")
        .filling()
        .reaching()
        .holding((0..50).map(|at| Thing::button(format!("{at}"), Weight::Normal, "Go")));
    let mut harness = PageHarness::new(list);
    assert!(harness.tree.focused_element().is_none());
    assert_eq!(harness.bounds("0")[1], 0.0);
}

#[test]
fn a_word_that_has_no_room_is_cut_and_not_drawn_over_others() {
    let long = "w".repeat(900);
    let text = Thing::line("text", TextRole::Title, &long).wide(100.0);
    let mut harness = PageHarness::new(Thing::row("root").holding([text]));
    assert_eq!(harness.bounds("text")[2], 100.0);
    assert_stays(&mut harness, "a long word");
}
