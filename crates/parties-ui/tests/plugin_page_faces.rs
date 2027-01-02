//! What the pages of a window keep of the pictures of members. The toolkit keeps
//! next to nothing in these tests, and that is for all of the process: so they
//! have a file of their own.

mod common;

use common::page::{PageHarness, wait_for};
use lurq::{
    images::{ImageData, ImageKey, ImageSizeCap, decoded_images},
    layout::quad::{Quad, QuadContent},
};
use parties_ui::fixtures::plugin_pages::{
    Thing,
    many::{crowd, crowded},
};

/// What the toolkit keeps at most: one picture of a member that is drawn 20 pixels
/// wide.
const LITTLE: usize = 48 * 48 * 4;
/// The largest pictures that have room together.
const FIT: u32 = 455;

/// A window with one picture that is no member's, which the toolkit keeps.
fn window() -> PageHarness {
    decoded_images().set_budget(LITTLE);
    let pixels = ImageData::from_rgba(vec![0; 16], 2, 2);
    decoded_images().insert(ImageKey::new(7), None, pixels);
    PageHarness::new(Thing::row("before"))
}

fn is_of_a_member(quad: &Quad) -> bool {
    matches!(quad.content, QuadContent::Image { .. })
}

fn pictures(harness: &mut PageHarness) -> usize {
    let quads = harness.quads();
    quads.iter().filter(|quad| is_of_a_member(quad)).count()
}

/// Lets as much time go by as a page needs for all that it waits for.
fn rests(harness: &mut PageHarness) {
    for _ in 0..20 {
        harness.advance_window(100);
    }
}

#[test]
fn a_still_page_decodes_each_picture_once_and_leaves_the_toolkit_its_own() {
    const COUNT: u32 = 12;
    let mut harness = window();
    harness.board.set_people(crowd(COUNT, 48));
    harness.show_page(crowded(COUNT, &[20.0]));
    wait_for(&mut harness, "all pictures", |harness| {
        pictures(harness) == COUNT as usize
    });
    let drawn = harness.drawn(rests);
    assert_eq!(drawn, 0);
    // Nor are they when the page is another one that shows the same.
    let list = |high: f32| {
        let members = (1..=COUNT).map(|id| {
            let member = Thing::avatar(format!("{id} 20"), id.into(), 20.0);
            Thing::row(format!("row {id}")).high(high).holding([member])
        });
        Thing::column("another").holding(members)
    };
    for high in [20.0, 24.0] {
        harness.show(list(high));
        assert_eq!(pictures(&mut harness), COUNT as usize);
    }
    rests(&mut harness);
    assert_eq!(harness.board.faces_decoded(), u64::from(COUNT));
    let own = decoded_images().state(ImageKey::new(7), None);
    assert!(own.is_some_and(|own| own.ready().is_some()));

    harness.show(Thing::row("without members"));
    assert_eq!(harness.board.face_bytes(), 0);
}

#[test]
fn what_the_window_has_of_a_member_already_is_drawn_at_once() {
    let mut harness = window();
    // Of a size no other test has: what the toolkit keeps is for all of them.
    let people = crowd(1, 50);
    let picture = people[0].avatar.picture.as_ref().expect("it has one");
    let size = ImageSizeCap::new(48, 48);
    let pixels = ImageData::from_rgba(vec![0; 36], 3, 3);
    decoded_images().insert(ImageKey::new(picture.key), Some(size), pixels);
    harness.board.set_people(people);
    harness.show_page(crowded(1, &[20.0]));
    assert_eq!(pictures(&mut harness), 1);
    assert_eq!(harness.board.faces_decoded(), 0);
}

#[test]
fn a_member_with_a_picture_has_no_letters_before_it_in_a_scene_or_outside() {
    let member = || Thing::avatar("1", 1, 24.0);
    let seat = Thing::row("seat").holding([member()]).at(200.0, 150.0);
    let scene = || Thing::scene("scene", 400.0, 300.0).filling().reaching();
    let pages = [
        ("outside", Thing::row("root").holding([member()])),
        ("in a thing of a scene", scene().holding([seat])),
        ("in a scene", scene().holding([member().at(200.0, 150.0)])),
    ];
    for (what, page) in pages {
        let mut harness = window();
        harness.board.set_people(crowd(1, 200));
        harness.put(page);
        // In every single picture from the first one on.
        for picture in 0..4 {
            harness.tree.pass_headless(&mut harness.app);
            let text = harness.text("1");
            assert_eq!(text, "", "{what}, in picture {picture}");
        }
        wait_for(&mut harness, "the picture", |harness| {
            assert_eq!(harness.text("1"), "", "{what}");
            pictures(harness) == 1
        });
        // And one without a picture has them at once.
        let mut people = crowd(1, 200);
        people[0].avatar.picture = None;
        harness.board.set_people(people);
        wait_for(&mut harness, "the letters", |harness| {
            harness.text("1") == "N"
        });
    }
}

#[test]
fn what_finds_no_room_is_letters_until_there_is_some() {
    let count = FIT + 3;
    let mut harness = window();
    harness.board.set_people(crowd(count, 8));
    harness.show_page(crowded(count, &[96.0]));
    wait_for(&mut harness, "all that have room", |harness| {
        pictures(harness) == FIT as usize
    });
    let letters = |harness: &mut PageHarness, first| {
        let has_letters = |id: &u32| harness.text(&format!("{id} 96")) == "N";
        (first..=count).filter(has_letters).collect::<Vec<_>>()
    };
    let last = [FIT + 1, FIT + 2, FIT + 3];
    for _ in 0..3 {
        assert_eq!(letters(&mut harness, 1), last);
        rests(&mut harness);
    }
    assert!(harness.board.face_bytes() <= 64 * 1024 * 1024);
    assert_eq!(harness.board.faces_decoded(), u64::from(FIT));

    // One member has no picture any more, and then another one is not on the page.
    let mut people = crowd(count, 8);
    people[9].avatar.picture = None;
    harness.board.set_people(people);
    wait_for(&mut harness, "the first of the three", |harness| {
        letters(harness, 1) == [10, last[1], last[2]]
    });
    let others = (2..=count).map(|id| Thing::avatar(format!("{id} 96"), id.into(), 96.0));
    harness.show(Thing::stack("crowd").holding(others));
    wait_for(&mut harness, "the second", |harness| {
        letters(harness, 2) == [10, last[2]]
    });
    assert_eq!(harness.board.faces_decoded(), u64::from(FIT) + 2);
}

#[test]
fn a_picture_that_comes_is_drawn_where_it_is_shown_and_nowhere_else() {
    const COUNT: u32 = 20;
    let mut harness = window();
    harness.show_page(crowded(COUNT, &[20.0]));
    let people = crowd(COUNT, 200);
    let drawn = harness.drawn(|harness| {
        harness.board.set_people(people);
        wait_for(harness, "all pictures", |harness| {
            pictures(harness) == COUNT as usize
        });
        rests(harness);
    });
    // Each once without its picture and once with it, or with it at once if it came
    // before the node was drawn.
    let count = COUNT as usize;
    assert!((count..=2 * count).contains(&drawn), "{drawn}");
}

#[test]
fn the_picture_of_a_member_in_a_scene_is_made_for_what_it_covers() {
    let mut harness = window();
    harness.board.set_people(crowd(1, 200));
    // A scene of 400 in a window of 800, and in that what is twice as large.
    let scene = || {
        let seat = Thing::row("seat").holding([Thing::avatar("1", 1, 24.0)]);
        let seat = seat.at(100.0, 100.0).placed(|place| place.scale = 2.0);
        Thing::scene("scene", 400.0, 300.0).holding([seat])
    };
    harness.show(scene().filling().reaching());
    wait_for(&mut harness, "the picture", |harness| {
        pictures(harness) == 1
    });
    let side = |harness: &PageHarness| (harness.board.face_bytes() as f64 / 4.0).sqrt();
    // It is 96 wide there, and 48 after that.
    assert_eq!(side(&harness), 192.0);
    // A smaller window: it is decoded once more, and the large one goes.
    harness.tree.resize(400, 300);
    harness.pass();
    wait_for(&mut harness, "the smaller one", |harness| {
        pictures(harness) == 1 && harness.board.faces_decoded() == 2
    });
    assert_eq!(side(&harness), 128.0);
}

#[test]
fn the_picture_of_a_member_is_round() {
    let mut harness = window();
    harness.board.set_people(crowd(1, 48));
    harness.show_page(crowded(1, &[40.0]));
    wait_for(&mut harness, "the picture", |harness| {
        pictures(harness) == 1
    });
    let of_the_node = harness.bounds("1 40");
    let quads = harness.quads();
    let picture = quads.iter().find(|quad| is_of_a_member(quad));
    let picture = picture.expect("it is there");
    let place = [picture.x, picture.y, picture.width, picture.height];
    assert_eq!(place, of_the_node);
    let circle = picture.clip.rounded[0].expect("it is cut");
    assert_eq!([circle.x, circle.y, circle.width, circle.height], place);
    let radius = circle.radius;
    let corners = [
        radius.top_left,
        radius.top_right,
        radius.bottom_right,
        radius.bottom_left,
    ];
    assert_eq!(corners, [20.0; 4]);
}
