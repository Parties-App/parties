//! What is faded as a whole held to what the client counts for it: pages come at
//! random, with things that are turned, scaled and round, that scroll, lie in each other
//! and are larger than what they lie in, and with every control there is, in less room
//! than it has to have. No layer may be larger than what was counted for it, and while
//! things are on their way the toolkit may not keep more than is counted for all.

#![cfg(windows)]

mod common;

use common::{
    card::{Screen, on_a_window},
    dice::Dice,
    page::{Begins, PageHarness},
};
use parties_plugin_api::page::{
    Align, Axis, Color, Curve, Element, Entrance, Fill, Justify, Length, Motion, Placement,
    Progress, ProgressValue, Shadow, Shape, TextRole, ThemeColor, Weight,
};
use parties_ui::fixtures::plugin_pages::{Thing, button, plain};
use winit::window::Window;

const SEEDS: u64 = 300;
/// Of 15,000 these alone were wrong once more: for a padding wider than its node, and for
/// what is drawn at a smooth edge.
const LATE: [u64; 6] = [5_748, 8_335, 9_678, 12_447, 13_667, 14_432];
const MIB: usize = 1024 * 1024;
/// What is faded in all pages together takes this at most.
const MOST: usize = 256 * MIB;
/// Things in the scene of a page at random.
const THINGS: usize = 3;
const WORDS: &str = "Somebody with a rather long name, and more to say than there is room";

fn length(dice: &mut Dice) -> Length {
    match dice.next(6) {
        0 | 1 => Length::Content,
        2 => Length::Share(1.0),
        _ => Length::Pixels(dice.one_of(&[0.0, 4.0, 12.0, 60.0, 250.0, 900.0])),
    }
}

/// With everything a page can say of how it looks.
fn styled(thing: Thing, dice: &mut Dice) -> Thing {
    thing.styled(|style| {
        (style.width, style.height) = (length(dice), length(dice));
        style.radius = dice.one_of(&[0.0, 0.0, 1.0, 12.0]);
        style.gap = dice.one_of(&[0.0, 5.0]);
        style.align = dice.one_of(&[Align::Start, Align::Center, Align::End, Align::Stretch]);
        let all = [Justify::Start, Justify::Center, Justify::End];
        style.justify = dice.one_of(&all);
        let sides = [(); 4].map(|()| dice.one_of(&[0.0, 0.0, 3.0, 20.0]));
        [
            style.padding.top,
            style.padding.right,
            style.padding.bottom,
            style.padding.left,
        ] = sides;
        let raised = Color::Theme(ThemeColor::Raised);
        style.fill = (dice.next(3) == 0).then_some(Fill::Solid(raised));
        style.border = (dice.next(5) == 0).then_some(Color::Theme(ThemeColor::Line));
        style.shadow = dice.one_of(&[None, None, None, Some(Shadow::Small), Some(Shadow::Large)]);
    })
}

fn leaf(key: String, dice: &mut Dice) -> Thing {
    let long = WORDS.repeat(10);
    let words = dice.one_of(&["", "Ok", WORDS, &long]);
    let progress = |shape| Progress {
        label: plain("How far it is"),
        shape,
        value: ProgressValue::Fixed(0.5),
    };
    let role = dice.one_of(&[TextRole::Title, TextRole::Body, TextRole::Number]);
    match dice.next(16) {
        0 => Thing::line(key, role, words),
        1 => Thing::words(key, role, dice.one_of(&[0, 1, 3]), plain(words)),
        2 => Thing::icon(key, "clock"),
        3 => Thing::image(key, "none.png"),
        4 => Thing::avatar(key, 1, dice.one_of(&[10.0, 64.0])),
        5 => Thing::progress(key, progress(Shape::Bar)),
        6 => Thing::progress(key, progress(Shape::Ring)),
        7 => Thing::link(key, role, words, "https://example.org/"),
        8 => Thing::sign(key, "close", "Remove"),
        9 => Thing::button(key, Weight::Primary, words),
        10 => {
            let mut button = button(Weight::Normal, words);
            button.icon = Some("clock".to_owned());
            Thing::pressed(key, button)
        }
        11 => Thing::field(key, "Name", "Somebody"),
        12 => Thing::slider(key, "How loud", 0.0, [0.0, 100.0, 1.0]),
        13 => Thing::toggle(key, words, true),
        14 => Thing::clock(key, role, 1, true),
        _ => Thing::new(key, Element::Divider),
    }
}

fn something(key: String, deep: usize, dice: &mut Dice) -> Thing {
    let is_holder = deep > 0 && dice.next(4) > 0;
    let thing = if is_holder {
        let holder = match dice.next(5) {
            0 | 1 => Thing::stack(key.clone()),
            2 => Thing::row(key.clone()),
            3 => Thing::column(key.clone()),
            _ => Thing::scroll(key.clone()).changed(|element| {
                if let Element::Scroll(scroll) = element {
                    scroll.axis = dice.one_of(&[Axis::Horizontal, Axis::Vertical]);
                }
            }),
        };
        let count = 1 + dice.next(3);
        let held = (0..count).map(|at| something(format!("{key} {at}"), deep - 1, dice));
        holder.holding(held.collect::<Vec<_>>())
    } else {
        leaf(key, dice)
    };
    styled(thing, dice)
}

fn page_at_random(dice: &mut Dice) -> Thing {
    let things = (0..THINGS).map(|at| {
        let thing = something(format!("thing {at}"), 2, dice);
        let place = Placement {
            x: 200.0 + dice.next(600) as f32,
            y: 200.0 + dice.next(300) as f32,
            degrees: dice.one_of(&[0.0, 0.0, 1.0, 7.0, 45.0, 90.0, 180.0]),
            scale: dice.one_of(&[1.0, 1.0, 0.3, 2.0]),
            above: 0,
        };
        thing.styled(|style| (style.place, style.opacity) = (Some(place), 0.5))
    });
    let scene = Thing::scene("scene", 1_000.0, 700.0).filling().reaching();
    scene.holding(things.collect::<Vec<_>>())
}

/// Each layer of random pages is as large as the client counted, or less.
fn no_layer_is_larger_than_it_was_counted(window: &Window) {
    let (mut looked, mut wrong) = (0, Vec::new());
    for size in [(1_000, 700), (3_840, 2_160)] {
        let begins = Begins {
            size,
            ..Begins::default()
        };
        let harness = PageHarness::with(Thing::row("nothing yet"), begins);
        let mut screen = Screen::of(harness, window);
        for seed in (1..=SEEDS).chain(LATE) {
            let page = page_at_random(&mut Dice::new(seed));
            screen.harness.show(page);
            let mut layers = screen.draws().layers;
            let mut counted = screen.harness.board.layer_bytes();
            layers.sort_unstable_by(|one, other| other.cmp(one));
            counted.sort_unstable_by(|one, other| other.cmp(one));
            looked += layers.len();
            let is_right = layers.len() <= counted.len()
                && layers.iter().zip(&counted).all(|(one, its)| one <= its);
            if !is_right {
                wrong.push(format!(
                    "seed {seed} at {size:?}: {layers:?}, and counted {counted:?}"
                ));
            }
        }
    }
    let told = wrong.join("\n");
    assert!(wrong.is_empty(), "{} are wrong:\n{told}", wrong.len());
    assert!(looked > 500, "{looked}");
}

/// Each with all it can have in it.
fn controls() -> [Thing; 7] {
    let full = Thing::field("full", "Name", "Somebody").changed(|element| {
        if let Element::TextField(field) = element {
            (field.icon, field.clear) = (Some("search".to_owned()), true);
        }
    });
    [
        Thing::toggle("toggle", "", true),
        Thing::slider("slider", "How loud", 0.0, [0.0, 100.0, 1.0]),
        Thing::field("field", "Name", "Somebody"),
        full.gap(90.0),
        Thing::link("link", TextRole::Body, "Who", "https://example.org/"),
        Thing::sign("sign", "close", "Remove"),
        Thing::button("button", Weight::Normal, "Call"),
    ]
}

/// Controls in a place 4 wide, which none of them has enough of, and that is too low as
/// well or high enough. It is turned a little: otherwise the toolkit cuts what is drawn
/// beside it.
fn what_a_control_has_to_have_is_counted(window: &Window) {
    let begins = Begins {
        size: (1_000, 700),
        ..Begins::default()
    };
    let harness = PageHarness::with(Thing::row("nothing yet"), begins);
    let mut screen = Screen::of(harness, window);
    let lower = controls().map(|control| control.sized(4.0, 4.0));
    let higher = controls().map(|control| control.sized(4.0, 40.0));
    let counted = lower.into_iter().chain(higher).map(|control| {
        let control = control.at(500.0, 350.0);
        let control = control.placed(|place| (place.scale, place.degrees) = (8.0, 1.0));
        let control = control.styled(|style| style.opacity = 0.5);
        let scene = Thing::scene("scene", 1_000.0, 700.0).filling().reaching();
        screen.harness.show(scene.holding([control]));
        let layers = screen.draws().layers;
        (layers, screen.harness.board.layer_bytes())
    });
    let counted: Vec<_> = counted.collect();
    let is_right = |(layers, counted): &(Vec<usize>, Vec<usize>)| {
        layers.len() == 1 && counted.len() == 1 && layers[0] <= counted[0]
    };
    assert!(
        counted.iter().all(is_right),
        "drawn and counted: {counted:?}"
    );
}

/// What a pale thing does between two pages.
#[derive(Clone, Copy, Debug)]
enum Does {
    Grows,
    Shrinks,
    Turns,
    /// It comes into the window from beside it.
    Comes,
}

/// So many pale things as wide as `side` in a scene of 1,000 by 700, before and after.
fn on_the_way(does: Does, count: usize, side: f32, is_there: bool) -> Thing {
    let things = (0..count).map(|at| {
        let thing = Thing::stack(format!("thing {at}")).sized(side, side * 0.7);
        let words = Thing::line(format!("says {at}"), TextRole::Label, "Somebody");
        let thing = thing.filled(ThemeColor::Raised).holding([words]);
        let (x, y) = (500.0 + at as f32 * 3.0, 350.0);
        let part = if is_there { 1.0 } else { 0.0 };
        let place = match does {
            Does::Grows => (x, 0.0, part),
            Does::Shrinks => (x, 0.0, 1.0 - part),
            Does::Turns => (x, part * 90.0, 1.0),
            Does::Comes => (x - (1.0 - part) * 1_000.0, 0.0, 1.0),
        };
        let place = Placement {
            x: place.0,
            y,
            degrees: place.1,
            scale: place.2,
            above: 0,
        };
        thing.styled(|style| {
            style.opacity = 0.5;
            style.place = Some(place);
            style.entrance = Some(Entrance {
                place: Some(place),
                opacity: 0.0,
            });
            style.motion = Some(Motion {
                ms: 1_500,
                delay_ms: 0,
                curve: Curve::Linear,
            });
        })
    });
    let scene = Thing::scene("scene", 1_000.0, 700.0).filling().reaching();
    scene.holding(things.collect::<Vec<_>>())
}

/// What is on its way may be of another size in every picture, and the toolkit keeps
/// a texture for each of them for a while.
fn what_is_on_its_way_leaves_nothing_behind(window: &Window) {
    for (does, count, side) in [
        (Does::Grows, 32, 200.0),
        (Does::Grows, 8, 700.0),
        (Does::Shrinks, 20, 400.0),
        (Does::Turns, 20, 300.0),
        (Does::Comes, 20, 300.0),
        (Does::Comes, 3, 900.0),
    ] {
        let begins = Begins {
            size: (3_840, 2_160),
            moving: true,
            ..Begins::default()
        };
        let mut harness = PageHarness::with(on_the_way(does, count, side, false), begins);
        harness.advance(20);
        let mut screen = Screen::of(harness, window);
        screen.draws();
        screen.harness.show(on_the_way(does, count, side, true));
        let mut most = 0;
        for _ in 0..100 {
            most = most.max(screen.draws().kept);
            screen.harness.advance(16);
        }
        let told = format!("{does:?} {count} of {side}: {} MiB", most / MIB);
        assert!(most <= MOST, "{told}");
        // At its place it is faded as a whole again.
        let layers = screen.draws().layers.len();
        assert_eq!(layers, count, "{told}");
    }
}

#[test]
fn what_is_faded_takes_no_more_than_is_counted_for_it() {
    on_a_window(|window| {
        no_layer_is_larger_than_it_was_counted(window);
        what_a_control_has_to_have_is_counted(window);
        what_is_on_its_way_leaves_nothing_behind(window);
    });
}
