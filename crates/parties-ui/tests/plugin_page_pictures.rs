//! The pictures of a page: decoded beside the window, to the size they have
//! there, within a bound, and changed without a gap.

mod common;

use std::time::Instant;

use common::page::{AT_MOST, PageHarness, give, wait_for};
use lurq::{app::events::ScrollPhase, images::ImageData, layout::quad::QuadContent};
use parties_plugin_api::page::{Element, Picture, Weight};
use parties_proto::bytes::Bytes;
use parties_ui::{
    fixtures::plugin_pages::{Thing, button, cover, hostile::full_of_pictures},
    theme::{LightId, Tokens},
};

const RED: [u8; 3] = [250, 10, 10];
const BLUE: [u8; 3] = [10, 10, 250];
/// What all pictures of a page take at most.
const MOST: usize = 64 * 1024 * 1024;

fn packed(name: &str) -> Picture {
    Picture::Packed(name.to_owned())
}

fn one(side: f32) -> PageHarness {
    let image = Thing::image("it", "cover.png").sized(side, side);
    PageHarness::new(Thing::row("root").holding([image]))
}

/// What is drawn of the picture of the node.
fn drawn(harness: &mut PageHarness, key: &str) -> Option<ImageData> {
    harness
        .look(key)
        .iter()
        .find_map(|quad| match &quad.content {
            QuadContent::Image { data, .. } => Some(data.clone()),
            _ => None,
        })
}

fn is_grey(harness: &mut PageHarness, key: &str) -> bool {
    harness.fill(key) == Some(Tokens::for_light(LightId::default()).block.fill)
}

fn wait_for_color(harness: &mut PageHarness, key: &str, color: [u8; 3]) {
    wait_for(harness, "the picture", |harness| {
        drawn(harness, key).is_some_and(|data| data.data()[..3] == color)
    });
}

#[test]
fn a_picture_is_grey_until_it_is_decoded_to_the_size_of_its_place() {
    let mut harness = one(100.0);
    assert!(drawn(&mut harness, "it").is_none() && !is_grey(&mut harness, "it"));
    let file = cover(1_000, RED, RED);
    harness.board.set_picture(&packed("cover.png"), Some(file));
    // The window had no turn since: nothing of it is decoded.
    harness.tree.pass_headless(&mut harness.app);
    wait_for_color(&mut harness, "it", RED);
    let data = drawn(&mut harness, "it").expect("it is there");
    assert_eq!((data.width(), data.height()), (100, 100));
    assert_eq!(harness.board.picture_bytes(), 100 * 100 * 4);
}

#[test]
fn one_that_is_shown_in_two_sizes_is_made_in_both_and_a_large_place_enlarges_none() {
    let images = [("small", 50.0), ("large", 120.0), ("huge", 500.0)];
    let images = images.map(|(key, side)| Thing::image(key, "cover.png").sized(side, side));
    let mut harness = PageHarness::new(Thing::row("root").holding(images));
    give(&mut harness, &packed("cover.png"), cover(200, RED, RED));
    let all = (50 * 50 + 120 * 120 + 200 * 200) * 4;
    wait_for(&mut harness, "all sizes", |harness| {
        let widths = ["small", "large", "huge"];
        let widths = widths.map(|key| drawn(harness, key).map(|data| data.width()));
        widths == [Some(50), Some(120), Some(200)]
    });
    assert_eq!(harness.board.picture_bytes(), all);
}

#[test]
fn another_file_takes_the_place_of_the_old_one_without_a_gap() {
    let mut harness = one(64.0);
    give(&mut harness, &packed("cover.png"), cover(1_500, RED, RED));
    wait_for_color(&mut harness, "it", RED);
    harness
        .board
        .set_picture(&packed("cover.png"), Some(cover(1_500, BLUE, BLUE)));
    let started = Instant::now();
    loop {
        harness.pass();
        let data = drawn(&mut harness, "it").expect("there is always one");
        if data.data()[..3] == BLUE {
            break;
        }
        assert_eq!(data.data()[..3], RED);
        assert!(started.elapsed() < AT_MOST);
    }
    // The old one is gone.
    assert_eq!(harness.board.picture_bytes(), 64 * 64 * 4);
}

#[test]
fn a_file_that_is_no_picture_leaves_its_place_empty() {
    let mut harness = one(64.0);
    give(
        &mut harness,
        &packed("cover.png"),
        Bytes::from_static(b"no picture"),
    );
    assert!(!is_grey(&mut harness, "it") && drawn(&mut harness, "it").is_none());
    // One whose header is right and whose pixels are not.
    let whole = cover(64, RED, BLUE);
    let broken = whole.slice(..whole.len() / 2);
    give(&mut harness, &packed("cover.png"), broken);
    wait_for(&mut harness, "that it is none", |harness| {
        !is_grey(harness, "it")
    });
    assert!(drawn(&mut harness, "it").is_none());
    // And the next one is drawn all the same.
    give(&mut harness, &packed("cover.png"), whole);
    wait_for(&mut harness, "the picture", |harness| {
        drawn(harness, "it").is_some()
    });
}

#[test]
fn what_the_page_does_not_show_any_more_is_let_go_of() {
    let mut harness = one(64.0);
    let file = cover(64, RED, RED);
    give(&mut harness, &packed("cover.png"), file.clone());
    wait_for_color(&mut harness, "it", RED);
    harness.show(Thing::row("root"));
    wait_for(&mut harness, "room", |harness| {
        harness.board.picture_bytes() == 0
    });
    // Nor is the file taken of one the page does not name.
    harness
        .board
        .set_picture(&packed("cover.png"), Some(file.clone()));
    harness.show(Thing::row("root").holding([Thing::image("it", "cover.png").sized(64.0, 64.0)]));
    assert!(drawn(&mut harness, "it").is_none() && !is_grey(&mut harness, "it"));
}

#[test]
fn a_page_has_so_much_for_its_pictures_and_the_rest_stays_grey() {
    // 600 x 600 pixels are 1.4 MB, so 46 of 64 have room.
    let (page, names) = full_of_pictures(600.0);
    let mut harness = PageHarness::new(Thing::row("before"));
    harness.show_page(page);
    let file = cover(600, RED, RED);
    for name in &names {
        harness.board.set_picture(name, Some(file.clone()));
    }
    harness.pass();
    let of_one = 600 * 600 * 4;
    let most = MOST / of_one;
    wait_for(&mut harness, "all that have room", |harness| {
        harness.board.picture_bytes() == most * of_one
    });
    // Nothing more comes: the thread that decodes has nothing left to do, which
    // a picture of another page shows.
    let mut other = one(10.0);
    give(&mut other, &packed("cover.png"), cover(10, BLUE, BLUE));
    wait_for_color(&mut other, "it", BLUE);
    harness.pass();
    assert_eq!(harness.board.picture_bytes(), most * of_one);
    assert!(drawn(&mut harness, "card 0").is_some());
    harness.tree.mouse_move(100.0, 100.0);
    let phase = ScrollPhase::Scroll;
    harness.tree.scroll(100.0, 100.0, 0.0, -1e6, phase);
    // Off the cards again: one under the pointer has another colour.
    harness.tree.mouse_move(790.0, 100.0);
    harness.advance(500);
    assert!(drawn(&mut harness, "card 63").is_none());
    assert!(is_grey(&mut harness, "card 63"));
}

#[test]
fn a_side_that_is_left_open_follows_the_file() {
    let images = [
        Thing::image("own", "cover.png"),
        Thing::image("by width", "cover.png").wide(30.0),
    ];
    let mut harness = PageHarness::new(Thing::column("root").holding(images));
    give(&mut harness, &packed("cover.png"), cover(60, RED, RED));
    wait_for(&mut harness, "its size", |harness| {
        harness.bounds("own")[2..] == [60.0, 60.0]
    });
    assert_eq!(harness.bounds("by width")[2..], [30.0, 30.0]);
}

#[test]
fn a_face_covers_its_button() {
    let picture = Picture::Given("card".to_owned());
    let mut face = button(Weight::Normal, "Ace of spades");
    face.face = Some(picture.clone());
    let mut harness = PageHarness::new(
        Thing::row("root").holding([Thing::pressed("card", face).sized(70.0, 100.0)]),
    );
    assert_eq!(harness.text("card"), "");
    give(&mut harness, &picture, cover(100, RED, RED));
    wait_for_color(&mut harness, "card", RED);
    harness.click("card");
    assert_eq!(harness.acted(), [common::page::pressed("card")]);
}

#[test]
fn a_face_says_nothing_of_how_large_its_button_is() {
    let picture = Picture::Given("card".to_owned());
    let faced = |key| {
        let mut face = button(Weight::Normal, "Ace of spades");
        face.face = Some(picture.clone());
        Thing::pressed(key, face)
    };
    let things = [
        Thing::row("row").holding([faced("beside")]),
        faced("own"),
        faced("said").sized(50.0, 70.0),
    ];
    let mut harness = PageHarness::new(Thing::column("root").wide(200.0).holding(things));
    give(&mut harness, &picture, cover(100, RED, RED));
    for (key, size) in [
        ("beside", [28.0, 34.0]),
        ("own", [28.0, 34.0]),
        ("said", [50.0, 70.0]),
    ] {
        wait_for_color(&mut harness, key, RED);
        assert_eq!(harness.bounds(key)[2..], size, "{key}");
        // And it covers all of it.
        let drawn = harness
            .look(key)
            .into_iter()
            .find(|quad| matches!(quad.content, QuadContent::Image { .. }));
        assert_eq!(
            drawn.map(|quad| [quad.width, quad.height]),
            Some(size),
            "{key}"
        );
    }
}

#[test]
fn a_node_can_show_another_picture() {
    let page = |name: &str| {
        let image = Thing::image("it", "one.png").sized(20.0, 20.0);
        let image = image.changed(|element| *element = Element::Image(packed(name)));
        Thing::row("root").holding([image])
    };
    let mut harness = PageHarness::new(page("one.png"));
    give(&mut harness, &packed("one.png"), cover(20, RED, RED));
    wait_for_color(&mut harness, "it", RED);
    harness.show(page("two.png"));
    give(&mut harness, &packed("two.png"), cover(20, BLUE, BLUE));
    wait_for_color(&mut harness, "it", BLUE);
    assert_eq!(harness.board.picture_bytes(), 20 * 20 * 4);
}

#[test]
fn a_size_nobody_shows_any_more_goes() {
    let page = |sides: &[f32]| {
        let image = |side: &f32| Thing::image(format!("{side}"), "cover.png").sized(*side, *side);
        Thing::row("root").holding(sides.iter().map(image))
    };
    let mut harness = PageHarness::new(page(&[10.0, 80.0]));
    give(&mut harness, &packed("cover.png"), cover(200, RED, RED));
    let both = (10 * 10 + 80 * 80) * 4;
    wait_for(&mut harness, "both", |harness| {
        harness.board.picture_bytes() == both
    });
    harness.show(page(&[10.0]));
    let one = 10 * 10 * 4;
    wait_for(&mut harness, "that it goes", |harness| {
        harness.board.picture_bytes() == one
    });
}

#[test]
fn pictures_that_change_places_are_never_grey() {
    // Each of them in two sizes, on other nodes each time.
    let page = |round: usize| {
        let places = [20.0, 20.0, 60.0, 60.0].into_iter().enumerate();
        let images = places.map(|(at, side)| {
            let name = ["one.png", "two.png"][(at + round) % 2];
            let key = format!("{} {at}", round / 2);
            Thing::image(key, name).sized(side, side)
        });
        Thing::row("root").holding(images)
    };
    let mut harness = PageHarness::new(page(0));
    give(&mut harness, &packed("one.png"), cover(200, RED, RED));
    give(&mut harness, &packed("two.png"), cover(200, BLUE, BLUE));
    let all = 2 * (20 * 20 + 60 * 60) * 4;
    wait_for(&mut harness, "all sizes", |harness| {
        harness.board.picture_bytes() == all
    });
    for round in 1..40 {
        harness.put(page(round));
        let clock = harness.clock();
        for _ in 0..4 {
            harness.tree.pass_headless(&mut harness.app);
            for at in 0..4 {
                let color = [RED, BLUE][(at + round) % 2];
                let data = drawn(&mut harness, &format!("{} {at}", round / 2));
                assert!(data.is_some_and(|data| data.data()[..3] == color));
            }
            harness.tree.tick_timers_at(clock);
        }
    }
}

#[test]
fn on_a_screen_with_more_pixels_a_picture_has_more() {
    let mut harness = one(50.0);
    harness.tree.set_scale_factor(2.0);
    harness.pass();
    give(&mut harness, &packed("cover.png"), cover(300, RED, RED));
    wait_for(&mut harness, "all its pixels", |harness| {
        drawn(harness, "it").is_some_and(|data| data.width() == 100)
    });
}

#[test]
fn in_a_scene_it_is_made_for_what_it_covers_on_the_screen() {
    let image = Thing::image("it", "cover.png").sized(100.0, 100.0);
    let image = image.at(200.0, 150.0).placed(|place| place.scale = 1.5);
    let scene = Thing::scene("scene", 400.0, 300.0).filling().reaching();
    // The window is twice as large as the scene, and then as large.
    let mut harness = PageHarness::new(scene.holding([image]));
    give(&mut harness, &packed("cover.png"), cover(1_000, RED, RED));
    wait_for(&mut harness, "the large one", |harness| {
        harness.board.picture_bytes() == 300 * 300 * 4
    });
    harness.tree.resize(400, 300);
    harness.pass();
    wait_for(&mut harness, "the small one", |harness| {
        harness.board.picture_bytes() == 150 * 150 * 4
    });
}
