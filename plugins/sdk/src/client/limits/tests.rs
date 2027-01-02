use parties_plugin_api::limits as api;

use super::*;
use crate::client::build::{linear, place, progress, rgb, scene, share, slider, text};
use crate::client::lay::lay;
use crate::client::node::{Any, Node};
use crate::testing::checked;
use crate::text::message;

#[test]
fn the_limits_are_those_a_client_checks_with() {
    assert_eq!(MAX_TEXT_CHARS, api::MAX_PAGE_TEXT_CHARS);
    assert_eq!(MAX_FIELD_CHARS, api::MAX_FIELD_CHARS);
    assert_eq!(MAX_MEASURE, api::MAX_MEASURE);
    assert_eq!(MAX_DEGREES, api::MAX_DEGREES);
    assert_eq!(MAX_SCALE, api::MAX_SCALE);
    assert_eq!(MAX_SHARE, api::MAX_SHARE);
    assert_eq!(MAX_SLIDER_END, api::MAX_SLIDER_END);
    assert_eq!(MIN_SLIDER_STEP, api::MIN_SLIDER_STEP);
    assert_eq!(MAX_SLIDER_STEPS, api::MAX_SLIDER_STEPS);
}

/// Numbers that come out of a division by nothing, a subtraction of two large
/// ones, or a stranger's message.
const WILD: [f32; 16] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::MAX,
    f32::MIN,
    f32::MIN_POSITIVE,
    -0.0,
    0.0,
    1e-10,
    -1e-4,
    0.5,
    -1.0,
    3.0,
    1e6,
    999_999_936.0,
    1e9,
];

fn shown(node: impl Into<Node<()>>) -> Vec<crate::wit::client::parties::plugin::ui::Node> {
    let nodes = lay(node.into()).nodes;
    let page = checked(nodes.clone());
    page.unwrap_or_else(|fault| panic!("{fault}: {nodes:#?}"));
    nodes
}

#[test]
fn no_number_of_a_style_takes_the_page_away() {
    for one in WILD {
        for other in WILD {
            let far = || place(one, other).turned(other).scaled(one);
            let inner: Node<(), Any> = text("x")
                .width(one)
                .height(share(other))
                .paddings(one, other, one, other)
                .radius(other)
                .opacity(one)
                .fill(linear(one, rgb(1, 2, 3), rgb(4, 5, 6)))
                .place(far())
                .comes_from(far())
                .into();
            shown(scene(one, other).gap(one).with(inner));
            shown(progress("x", other));
        }
    }
}

#[test]
fn every_slider_can_be_shown_and_one_with_a_length_is_as_it_was_given() {
    for least in WILD {
        for most in WILD {
            for value in WILD {
                for step in WILD {
                    shown(slider("x", value, least..=most, |_| ()).step(step));
                }
            }
        }
    }
    let nodes = shown(slider("x", 30.0, 20.0..=400.0, |_| ()).step(20.0));
    let Element::Slider(slider) = &nodes[0].element else {
        panic!("no slider");
    };
    let numbers = [slider.least, slider.value, slider.most, slider.step];
    assert_eq!(numbers, [20.0, 30.0, 400.0, 20.0]);
    assert!(slider.enabled);
}

#[test]
fn a_slider_without_a_length_stands_still() {
    for (least, most) in [(500.0, 500.0), (600.0, 500.0), (1e9, 1e9), (0.0, 0.0)] {
        let nodes = shown(slider("x", least, least..=most, |_| ()));
        let Element::Slider(slider) = &nodes[0].element else {
            panic!("no slider");
        };
        assert!(!slider.enabled, "from {least} to {most}");
        assert_eq!(slider.value, slider.least);
    }
}

#[test]
fn a_long_text_is_cut_wherever_it_stands() {
    use crate::client::build::{button, column, field, link, row, toggle};

    let long = "ж".repeat(5000);
    let of_message = || message("m").text("a", &*long);
    let page = column()
        .with(text(&*long).name(&*long))
        .with(text(of_message()))
        .with(button(&*long, ()))
        .with(field(&*long, &*long).most(2000))
        .with(field("x", &*long).most(0))
        .with(toggle(&*long, true, |_| ()))
        .with(link(&*long, "https://example.org/"))
        .with(slider(&*long, 0.0, 0.0..=1.0, |_| ()))
        .with(progress(&*long, 0.0))
        .with(row().name(of_message()));
    let nodes = shown(page);
    let Element::TextField(field) = &nodes[4].element else {
        panic!("no field");
    };
    assert_eq!((field.most, field.value.chars().count()), (1024, 1024));
}
