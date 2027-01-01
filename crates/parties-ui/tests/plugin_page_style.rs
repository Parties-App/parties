//! How the nodes of a page look and how much room they have.

mod common;

use common::page::{PageHarness, wait_for};
use lurq::{
    layout::quad::{Quad, QuadContent},
    node::color::Color as Drawn,
};
use parties_plugin_api::{
    limits::MAX_PAGE_NODES,
    page::{
        Align, Color, Fill, Justify, Length, Shadow, Sides, Style, TextRole, ThemeColor, Weight,
    },
};
use parties_ui::{
    components::plugin_page::PagePerson,
    fixtures::plugin_pages::{Thing, cover},
    model::{Avatar, Picture as Face},
    theme::{LightId, Tokens},
};

fn block(key: &str) -> Thing {
    Thing::row(key).sized(40.0, 20.0)
}

/// The page is as large as the window, 800 by 600, and holds `thing`.
fn alone(thing: Thing) -> PageHarness {
    PageHarness::new(Thing::stack("root").filling().reaching().holding([thing]))
}

fn styled(change: impl FnOnce(&mut Style)) -> PageHarness {
    alone(block("it").styled(change))
}

#[test]
fn a_padding_has_four_sides_and_a_gap_lies_between() {
    let sides = Sides {
        top: 1.0,
        right: 2.0,
        bottom: 4.0,
        left: 8.0,
    };
    for (holder, second) in [
        (Thing::row("it"), [58.0, 1.0]),
        (Thing::column("it"), [8.0, 31.0]),
        (Thing::stack("it"), [8.0, 1.0]),
        (Thing::scroll("it"), [8.0, 31.0]),
    ] {
        let it = holder.gap(10.0).styled(|style| style.padding = sides);
        let mut harness = alone(it.holding([block("one"), block("two")]));
        assert_eq!(harness.bounds("one")[..2], [8.0, 1.0]);
        assert_eq!(harness.bounds("two")[..2], second);
        let [_, _, width, height] = harness.bounds("it");
        assert_eq!(width, second[0] + 40.0 + 2.0);
        assert_eq!(height, second[1] + 20.0 + 4.0);
    }
}

#[test]
fn a_row_and_a_column_align_across_and_justify_along() {
    let ways = [
        (Align::Start, 0.0),
        (Align::Center, 40.0),
        (Align::End, 80.0),
    ];
    for (align, across) in ways {
        let page = |holder: Thing, justify| {
            let it = holder.styled(|style| (style.align, style.justify) = (align, justify));
            alone(
                it.sized(100.0, 100.0)
                    .holding([Thing::row("one").sized(20.0, 20.0)]),
            )
        };
        let mut row = page(Thing::row("it"), Justify::End);
        assert_eq!(row.bounds("one")[..2], [80.0, across]);
        let mut column = page(Thing::column("it"), Justify::Center);
        assert_eq!(column.bounds("one")[..2], [across, 40.0]);
        // A stack aligns from left to right as a column does.
        let mut stack = page(Thing::stack("it"), Justify::End);
        assert_eq!(stack.bounds("one")[..2], [across, 80.0]);
    }
    let between = Thing::row("it")
        .sized(100.0, 20.0)
        .styled(|style| style.justify = Justify::Between);
    let mut harness = alone(between.holding([block("one"), block("two")]));
    assert_eq!(harness.bounds("two")[0], 60.0);
}

#[test]
fn what_is_stretched_is_as_long_as_the_others_make_it() {
    let it = Thing::column("it")
        .styled(|style| style.align = Align::Stretch)
        .holding([block("wide").wide(90.0), Thing::row("one").high(10.0)]);
    let mut harness = alone(it);
    assert_eq!(harness.bounds("one"), [0.0, 20.0, 90.0, 10.0]);
}

#[test]
fn shares_divide_what_is_left() {
    let share = |key: &str, share| {
        Thing::row(key)
            .high(20.0)
            .styled(|style| style.width = Length::Share(share))
    };
    let row = Thing::row("it").wide(400.0).gap(20.0);
    let mut harness = alone(row.holding([block("one"), share("two", 1.0), share("three", 3.0)]));
    assert_eq!(harness.bounds("two"), [60.0, 0.0, 80.0, 20.0]);
    assert_eq!(harness.bounds("three"), [160.0, 0.0, 240.0, 20.0]);
    // Where all are 0 nobody gets anything.
    let row = Thing::row("it").wide(400.0);
    let mut harness = alone(row.holding([share("one", 0.0), share("two", 0.0)]));
    assert_eq!(harness.bounds("one"), [0.0, 0.0, 0.0, 20.0]);
    assert_eq!(harness.bounds("two"), [0.0, 0.0, 0.0, 20.0]);
}

#[test]
fn a_share_across_is_the_whole_whatever_the_others_ask_for() {
    let whole = Thing::row("whole").high(20.0).filling();
    let column = Thing::column("it")
        .wide(200.0)
        .styled(|style| style.align = Align::Center);
    let mut harness = alone(column.holding([whole, block("own")]));
    assert_eq!(harness.bounds("whole"), [0.0, 0.0, 200.0, 20.0]);
    assert_eq!(harness.bounds("own"), [80.0, 20.0, 40.0, 20.0]);
    // In a stack as large as what is in it, it is as large as the others are.
    let whole = Thing::row("whole").filling().reaching();
    let mut harness = alone(Thing::stack("it").holding([whole, block("own")]));
    assert_eq!(harness.bounds("whole"), [0.0, 0.0, 40.0, 20.0]);
}

#[test]
fn every_word_for_a_colour_is_the_one_of_the_light() {
    let page = |fill| alone(block("it").filled(fill));
    for light in LightId::ALL {
        let tokens = Tokens::for_light(light);
        let words = [
            (ThemeColor::Surface, tokens.ground()),
            (ThemeColor::Raised, tokens.block.fill),
            (ThemeColor::Line, tokens.divider),
            (ThemeColor::Ink, tokens.text),
            (ThemeColor::QuietInk, tokens.text_secondary),
            (ThemeColor::Accent, tokens.accent),
            (ThemeColor::Good, tokens.online),
            (ThemeColor::Warning, tokens.idle),
            (ThemeColor::Danger, tokens.danger_label),
        ];
        for (word, color) in words {
            let mut harness = page(word);
            // It was drawn in another light before.
            harness.light.set(light);
            harness.pass();
            assert_eq!(harness.fill("it"), Some(color), "{word:?} in {light:?}");
        }
    }
}

#[test]
fn a_colour_of_its_own_stays_in_every_light() {
    let own = Fill::Solid(Color::Rgba([1, 2, 3, 128]));
    let mut harness = styled(|style| style.fill = Some(own));
    assert_eq!(harness.fill("it"), Some(Drawn::new(1, 2, 3, 128)));
}

/// The first and the last colour of what runs behind the node, which way that
/// goes, and its kind.
fn run(harness: &mut PageHarness) -> ([[f32; 4]; 2], [f32; 2], u32) {
    let look = harness.look("it");
    let gradient = look.iter().find_map(|quad| match &quad.content {
        QuadContent::Rect {
            gradient: Some(gradient),
            ..
        } => Some(gradient.clone()),
        _ => None,
    });
    let gradient = gradient.expect("a run of colours");
    let of = |at: usize| gradient.stops[at].color;
    (
        [of(0), of(gradient.stops.len() - 1)],
        gradient.dir,
        gradient.kind,
    )
}

#[test]
fn colours_run_along_a_line_or_from_the_middle() {
    let (from, to) = (Color::Rgba([255, 0, 0, 255]), Color::Rgba([0, 0, 255, 255]));
    let linear = |degrees| {
        let mut harness = styled(|style| style.fill = Some(Fill::Linear { degrees, from, to }));
        run(&mut harness)
    };
    let (colors, right, kind) = linear(90.0);
    assert!(colors[0][0] > 0.9 && colors[1][2] > 0.9);
    assert!(right[0] > 0.9 && right[1].abs() < 0.01, "{right:?}");
    let (_, down, _) = linear(180.0);
    assert!(down[1] > 0.9 && down[0].abs() < 0.01, "{down:?}");
    let mut harness = styled(|style| style.fill = Some(Fill::Radial { from, to }));
    let (colors, _, radial) = run(&mut harness);
    assert!(colors[0][0] > 0.9 && colors[1][2] > 0.9);
    assert_ne!(kind, radial);
}

#[test]
fn a_border_an_edge_a_shadow_and_an_opacity_are_drawn() {
    let mut harness = styled(|style| {
        style.border = Some(Color::Theme(ThemeColor::Accent));
        style.radius = 7.0;
        style.shadow = Some(Shadow::Large);
        style.fill = Some(Fill::Solid(Color::Theme(ThemeColor::Raised)));
    });
    let accent = Tokens::for_light(LightId::default()).accent;
    let look = harness.look("it");
    let has_border = |quad: &Quad| {
        let border = quad.border.and_then(|border| border.left);
        border.is_some_and(|border| (border.width, border.color) == (1.0, accent))
    };
    assert!(look.iter().any(has_border));
    let is_round = |quad: &Quad| {
        quad.border_radius
            .is_some_and(|radius| radius.top_left == 7.0)
    };
    assert!(look.iter().any(is_round));
    let is_shadow = |quad: &Quad| matches!(quad.content, QuadContent::BoxShadow(_));
    assert!(look.iter().any(is_shadow));
    // It takes no room: what has a border has its content in the same place.
    assert_eq!(harness.bounds("it")[2..], [40.0, 20.0]);

    let mut bare = styled(|style| style.fill = Some(Fill::Solid(Color::Theme(ThemeColor::Raised))));
    let look = bare.look("it");
    assert!(
        !look
            .iter()
            .any(|quad| has_border(quad) || is_round(quad) || is_shadow(quad))
    );
}

/// How much of what lies in exactly the place of the node is seen, from 0 to
/// 255: no quad is faded as a whole, unless it is a picture.
fn seen(harness: &mut PageHarness, key: &str) -> Vec<u8> {
    let look = harness.look(key);
    assert!(look.iter().all(|quad| quad.opacity == 1.0));
    let colors = look.iter().filter_map(|quad| match &quad.content {
        QuadContent::Rect { color, .. } => Some(*color),
        _ => None,
    });
    colors.map(|color| color.a()).collect()
}

#[test]
fn all_that_is_faded_is_and_all_in_it_by_as_much_more() {
    let faded = |thing: Thing, opacity| {
        let thing = thing.filled(ThemeColor::Accent);
        thing.styled(|style| style.opacity = opacity)
    };
    let things = (0..MAX_PAGE_NODES / 2 - 1).map(|at| {
        // So low that all of them are in the window.
        let inner = faded(block(&format!("in {at}")).high(0.25), 0.5);
        faded(block(&at.to_string()).high(0.5), 0.5).holding([inner])
    });
    let page = |opacity| {
        let things = Thing::column("things").holding(things.clone());
        Thing::stack("root").holding([things.styled(|style| style.opacity = opacity)])
    };
    let mut harness = PageHarness::new(page(1.0));
    for at in [0, 64, 500, 998] {
        assert_eq!(seen(&mut harness, &at.to_string()), [128], "{at}");
        assert_eq!(seen(&mut harness, &format!("in {at}")), [64], "{at}");
    }
    // What lies deep hears of it when what is around it is another.
    harness.show(page(0.0));
    assert_eq!(seen(&mut harness, "in 998"), [0]);
}

#[test]
fn the_picture_of_a_member_is_faded_as_well() {
    let page = |opacity| {
        let face = Thing::avatar("face", 1, 40.0);
        let face = face.styled(|style| style.opacity = opacity);
        Thing::stack("root").holding([face])
    };
    let mut harness = PageHarness::new(page(1.0));
    let file = cover(40, [200, 2, 3], [1, 200, 3]);
    let picture = Face::from_bytes(file.to_vec());
    harness.board.set_people([PagePerson {
        user_id: 1,
        name: "Nora".to_owned(),
        avatar: Avatar::monogram("Nora").with_picture(Some(picture)),
    }]);
    let mut seen = |opacity| {
        harness.show(page(opacity));
        let picture = |harness: &mut PageHarness| {
            let quads = harness.quads();
            let is_picture = |quad: &&Quad| matches!(quad.content, QuadContent::Image { .. });
            quads.iter().find(is_picture).map(|quad| quad.opacity)
        };
        wait_for(&mut harness, "the picture", |harness| {
            picture(harness).is_some()
        });
        picture(&mut harness).expect("it is there")
    };
    assert_eq!([1.0, 0.5].map(&mut seen), [1.0, 0.5]);
}

#[test]
fn a_shadow_is_small_or_large_or_none() {
    let shadow = |shadow| {
        let quads = styled(|style| style.shadow = shadow).quads();
        quads.iter().find_map(|quad| match &quad.content {
            QuadContent::BoxShadow(shadow) => Some((shadow.offset_y, shadow.blur, shadow.color)),
            _ => None,
        })
    };
    let large = Tokens::for_light(LightId::default()).menu.shadow;
    let large = large.map(|shadow| (shadow.offset_y, shadow.blur, shadow.color));
    assert!(large.is_some());
    assert_eq!(shadow(None), None);
    assert_eq!(
        shadow(Some(Shadow::Small)),
        Some((3.0, 8.0, Drawn::new(0, 0, 0, 0x59)))
    );
    assert_eq!(shadow(Some(Shadow::Large)), large);
}

#[test]
fn a_button_takes_the_look_the_page_gives_it() {
    let button = Thing::button("it", Weight::Primary, "Raise")
        .sized(120.0, 50.0)
        .filled(ThemeColor::Good)
        .ink(ThemeColor::Surface);
    let mut harness = alone(button);
    assert_eq!(harness.bounds("it")[2..], [120.0, 50.0]);
    let tokens = Tokens::for_light(LightId::default());
    assert_eq!(harness.fill("it"), Some(tokens.online));
    let quads = harness.quads();
    let ink = quads.iter().find_map(|quad| match &quad.content {
        QuadContent::Text { text, style, .. } if text == "Raise" => Some(style.color),
        _ => None,
    });
    assert_eq!(ink, Some(tokens.ground()));
}

#[test]
fn a_text_has_the_padding_and_the_look_of_its_node() {
    let text = Thing::line("it", TextRole::Body, "words")
        .filled(ThemeColor::Raised)
        .styled(|style| {
            style.padding = Sides {
                top: 3.0,
                right: 5.0,
                bottom: 3.0,
                left: 5.0,
            }
        });
    let plain = alone(Thing::line("it", TextRole::Body, "words")).bounds("it");
    let mut harness = alone(text);
    let [_, _, width, height] = harness.bounds("it");
    assert_eq!([width, height], [plain[2] + 10.0, plain[3] + 6.0]);
    let tokens = Tokens::for_light(LightId::default());
    assert_eq!(harness.fill("it"), Some(tokens.block.fill));
}

#[test]
fn a_child_that_asks_for_something_else_is_laid_out_anew_with_the_others() {
    let page = |width| {
        let one = block("one").styled(|style| style.width = width);
        let column = Thing::column("it")
            .wide(200.0)
            .styled(|style| style.align = Align::Center);
        Thing::stack("root").holding([column.holding([one, block("two")])])
    };
    let mut harness = PageHarness::new(page(Length::Pixels(40.0)));
    assert_eq!(harness.bounds("one")[..3], [80.0, 0.0, 40.0]);
    harness.show(page(Length::Share(1.0)));
    assert_eq!(harness.bounds("one")[..3], [0.0, 0.0, 200.0]);
    assert_eq!(harness.bounds("two")[..3], [80.0, 20.0, 40.0]);
    harness.show(page(Length::Pixels(60.0)));
    assert_eq!(harness.bounds("one")[..3], [70.0, 0.0, 60.0]);
}
