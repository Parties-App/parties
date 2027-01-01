//! What the toolkit has to do for a page on which much changes. It is counted
//! here and not timed: the times are in `docs/spikes/025-drawing-pages-of-plugins.md`.

mod common;

use std::{collections::BTreeSet, time::Duration};

use common::page::{PageHarness, Render, pressed, wait_for};
use lurq::{app::events::ScrollPhase, layout::quad::QuadContent};
use parties_plugin_api::page::{TextRole, Weight};
use parties_ui::{
    components::plugin_page::PagePerson,
    fixtures::plugin_pages::{
        Thing, cover,
        many::{Kind, Other, many, pictured_people},
    },
    model::{Avatar, Picture},
};

/// How many things are on a page: many, and few enough to draw all pages soon.
const COUNT: u32 = 499;

/// What was put in its place by itself: for each of these the toolkit looks
/// through all of the window.
fn by_themselves(renders: &[Render]) -> usize {
    renders.iter().filter(|render| render.is_by_itself).count()
}

#[test]
fn a_page_on_which_everything_changes_is_put_in_its_place_as_one() {
    for kind in Kind::ALL {
        for other in Other::ALL {
            let mut harness = PageHarness::new(Thing::row("before"));
            harness.show_page(many(kind, other, COUNT, 0));
            let renders = harness.renders(|harness| harness.show_page(many(kind, other, COUNT, 1)));
            // What a picture is decoded for, and how long a bar is, are heard
            // by 64 at a time after that.
            assert!(
                by_themselves(&renders) <= 4 * 64,
                "{kind:?} {other:?}: {} by themselves",
                by_themselves(&renders)
            );
        }
    }
}

fn lines(count: u32, changed: u32, round: u32) -> Thing {
    let lines = (0..count).map(|at| {
        let says = if at < changed { round } else { 0 };
        let line = Thing::line(format!("line {at}"), TextRole::Body, &format!("{says}"));
        // Each in something of its own.
        Thing::row(format!("row {at}")).holding([line])
    });
    Thing::scroll("list")
        .filling()
        .reaching()
        .holding([Thing::column("lines").holding(lines)])
}

#[test]
fn what_changes_is_drawn_alone_or_with_all_it_lies_in() {
    const MANY: u32 = 65;
    for (changed, drawn, of_them_by_themselves) in [
        (1, 1, 1),
        (MANY - 1, 64, 64),
        // With the rows they lie in, the column and the list: the others stay.
        (MANY, 2 * 65 + 2, 1),
    ] {
        let mut harness = PageHarness::new(lines(200, changed, 0));
        let untouched = harness.node("line 199");
        let renders = harness.renders(|harness| harness.show(lines(200, changed, 1)));
        assert_eq!(renders.len(), drawn, "{changed}");
        assert_eq!(by_themselves(&renders), of_them_by_themselves, "{changed}");
        let last = format!("line {}", changed - 1);
        assert_eq!(harness.text(&last), "1");
        assert_eq!(harness.text(&format!("line {changed}")), "0");
        assert_eq!(harness.node("line 199"), untouched);
    }
}

#[test]
fn a_page_drawn_as_one_keeps_what_the_person_does_on_it() {
    let page = |round| {
        let buttons = (0..100).map(|at| {
            let label = format!("{at} {round}");
            Thing::button(format!("button {at}"), Weight::Normal, &label)
        });
        let list = Thing::scroll("list").filling().reaching();
        list.holding(buttons)
    };
    let mut harness = PageHarness::new(page(0));
    // The keyboard shows what it is on, so it comes before the wheel.
    harness.key("Tab");
    let (x, y) = harness.middle("button 5");
    let wheel = ScrollPhase::Scroll;
    harness.tree.scroll(x, y, 0.0, -100.0, wheel);
    harness.pass();
    harness.press("button 9");
    let at = harness.middle("button 9");
    let (focused, scrolled) = (harness.focused(), harness.bounds("button 5"));
    assert!(focused.is_some() && scrolled[1] < y - 17.0, "{scrolled:?}");
    let button = harness.node("button 9");

    let renders = harness.renders(|harness| harness.show(page(1)));
    assert_eq!(by_themselves(&renders), 1);
    assert_eq!(harness.node("button 9"), button);
    assert_eq!(harness.focused(), focused);
    assert_eq!(harness.bounds("button 5")[1], scrolled[1]);
    harness.let_go(at);
    assert_eq!(harness.acted(), [pressed("button 9")]);
}

/// The places of the pictures that are drawn.
fn pictures(harness: &mut PageHarness) -> Vec<[f32; 4]> {
    let quads = harness.quads();
    let images = quads
        .iter()
        .filter(|quad| matches!(quad.content, QuadContent::Image { .. }));
    images
        .map(|quad| [quad.x, quad.y, quad.width, quad.height])
        .collect()
}

/// How many different pictures are drawn.
fn different_pictures(harness: &mut PageHarness) -> usize {
    let quads = harness.quads();
    let ids = quads.iter().filter_map(|quad| match &quad.content {
        QuadContent::Image { data, .. } => Some(data.id()),
        _ => None,
    });
    ids.collect::<BTreeSet<_>>().len()
}

#[test]
fn a_member_with_a_picture_is_one_thing_to_the_toolkit() {
    let people = pictured_people();
    let all = people.len();
    let mut harness = PageHarness::new(Thing::row("before"));
    harness.board.set_people(people);
    harness.show_page(many(Kind::Face, Other::Content, COUNT, 0));
    wait_for(&mut harness, "all pictures", |harness| {
        different_pictures(harness) == all
    });
    // Those out of view are drawn in some turns after that.
    for _ in 0..20 {
        harness.advance_window(100);
    }
    let renders = harness.renders(|harness| {
        harness.show_page(many(Kind::Face, Other::Content, COUNT, 1));
    });
    let others: Vec<_> = renders
        .iter()
        .filter(|render| !render.component.ends_with("NodeView"))
        .collect();
    assert!(others.is_empty(), "{others:?}");
    assert_eq!(renders.len(), COUNT as usize + 1);
}

fn faces(count: u32) -> Thing {
    let rows = (0..count).step_by(20).map(|first| {
        let faces =
            (first..count.min(first + 20)).map(|at| Thing::avatar(format!("face {at}"), 1, 20.0));
        Thing::row(format!("row {first}")).holding(faces)
    });
    Thing::column("faces").holding(rows)
}

fn somebody(user_id: u64, picture: &[u8]) -> PagePerson {
    PagePerson {
        user_id,
        name: "Nora".to_owned(),
        avatar: Avatar::monogram("Nora").with_picture(Some(Picture::from_bytes(picture))),
    }
}

#[test]
fn faces_whose_picture_came_are_drawn_in_turns_and_a_broken_one_is_letters() {
    const FACES: usize = 200;
    /// Each at least 2 ms after the one before.
    const TRIES: u32 = 10_000;
    let mut harness = PageHarness::new(faces(FACES as u32));
    // One that no other test has decoded, and large: it comes after the page.
    let file = cover(3_000, [3, 7, 9], [200, 4, 77]);
    harness.board.set_people([somebody(1, &file)]);
    harness.pass();
    assert_eq!(harness.text("face 0"), "");
    let mut most = 0;
    for _ in 0..TRIES {
        let renders = harness.renders(|harness| {
            harness.tree.pass_headless(&mut harness.app);
        });
        most = most.max(renders.len());
        let clock = harness.clock();
        harness.tree.tick_timers_at(clock);
        if pictures(&mut harness).len() == FACES {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(pictures(&mut harness).len(), FACES);
    assert!(most <= 64, "{most} at once");

    harness
        .board
        .set_people([somebody(1, b"no picture at all")]);
    wait_for(&mut harness, "the letter", |harness| {
        harness.text("face 0") == "N" && harness.text("face 199") == "N"
    });
    assert!(pictures(&mut harness).is_empty());
}
