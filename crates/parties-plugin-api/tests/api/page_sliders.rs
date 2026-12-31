//! Where a slider ends, where it stands and how far it goes at once.

use parties_plugin_api::limits::{MAX_SLIDER_END, MAX_SLIDER_STEPS, MIN_SLIDER_STEP};
use parties_plugin_api::page::{Element, Slider};

use crate::pages::{is_page, plain};

fn is_slider(value: f32, least: f32, most: f32, step: f32) -> bool {
    is_page(Element::Slider(Slider {
        label: plain("volume"),
        value,
        least,
        most,
        step,
        enabled: true,
    }))
}

#[test]
fn a_slider_stands_between_its_ends() {
    assert!(is_slider(0.0, 0.0, 1.0, 0.0));
    assert!(is_slider(1.0, 0.0, 1.0, 1.0));
    assert!(!is_slider(1.0_f32.next_up(), 0.0, 1.0, 0.0));
    assert!(!is_slider(-0.1, 0.0, 1.0, 0.0));
    assert!(!is_slider(0.0, 0.0, 1.0, -0.1));
    assert!(!is_slider(1.0, 2.0, 1.0, 0.0));
    for number in [f32::NAN, f32::INFINITY] {
        assert!(!is_slider(number, 0.0, 1.0, 0.0));
        assert!(!is_slider(0.0, -number, 1.0, 0.0));
        assert!(!is_slider(0.0, 0.0, number, 0.0));
        assert!(!is_slider(0.0, 0.0, 1.0, number));
    }
}

/// What is left above the least raise can be less than a blind.
#[test]
fn a_step_can_be_longer_than_the_slider() {
    assert!(is_slider(960.0, 960.0, 970.0, 20.0));
    // 0.7 - 0.1 is a little less than 0.6.
    assert!(is_slider(0.1, 0.1, 0.7, 0.6));
    assert!(is_slider(0.0, 0.0, 1.0, MAX_SLIDER_END));
    assert!(!is_slider(0.0, 0.0, 1.0, MAX_SLIDER_END.next_up()));
}

#[test]
fn a_slider_has_a_length_and_an_end() {
    let far = MAX_SLIDER_END;
    assert!(is_slider(0.0, -far, far, 0.0));
    assert!(!is_slider(0.0, -far, far.next_up(), 0.0));
    assert!(!is_slider(0.0, (-far).next_down(), far, 0.0));
    assert!(is_slider(0.0, 0.0, MIN_SLIDER_STEP, 0.0));
    assert!(!is_slider(0.0, 0.0, 0.000_999, 0.0));
    assert!(!is_slider(far, far, far, 0.0));
    assert!(!is_slider(1.0, 1.0, 1.0, 0.0));
}

/// Neither end is what it says to the last digit.
#[test]
fn a_thousandth_is_long_enough_wherever_it_lies() {
    for (least, most) in [(0.5, 0.501), (2.0, 2.001), (100.0, 100.001)] {
        assert!(is_slider(least, least, most, 0.0), "{least}");
        assert!(is_slider(-least, -most, -least, 0.0), "{least}");
    }
    for thousandths in 0..8000_u16 {
        let least = f32::from(thousandths) / 1000.0;
        let most = f32::from(thousandths + 1) / 1000.0;
        assert!(is_slider(least, least, most, 0.0), "{least}");
    }
    assert!(!is_slider(2.0, 2.0, 2.000_9, 0.0));
    assert!(!is_slider(100.0, 100.0, 100.000_9, 0.0));
}

#[test]
fn a_slider_can_stand_between_two_steps() {
    assert!(is_slider(0.3, 0.0, 1.0, 0.5));
}

#[test]
fn the_steps_of_a_slider_can_be_counted() {
    assert!(is_slider(0.0, 0.0, 1.0, MIN_SLIDER_STEP));
    assert!(!is_slider(0.0, 0.0, 1.0, MIN_SLIDER_STEP.next_down()));
    // The end that is further from 0 is the one that counts.
    for (least, most) in [(0.0, MAX_SLIDER_STEPS), (-MAX_SLIDER_STEPS, 0.0)] {
        assert!(is_slider(0.0, least, most, 1.0));
        assert!(!is_slider(0.0, least, most, 1.0_f32.next_down()));
    }
    // However short it is: of these steps an `f32` has none.
    let most = MAX_SLIDER_END;
    assert!(!is_slider(most, most - 64.0, most, 1.0));
    assert!(is_slider(most, most - 64.0, most, 1000.0));
    // A millionth always passes, also where a float rounds.
    for exponent in -3..=9 {
        let most = 10.0_f32.powi(exponent);
        let step = (most / 1e6).max(MIN_SLIDER_STEP);
        assert!(is_slider(0.0, 0.0, most, step), "{most}");
    }
}

/// The least step at the furthest end still leads somewhere else.
#[test]
fn every_step_of_a_slider_is_another_number() {
    let step = MAX_SLIDER_END / MAX_SLIDER_STEPS;
    let least = MAX_SLIDER_END - 4.0 * step;
    assert!(is_slider(least, least, MAX_SLIDER_END, step));
    let places: Vec<f32> = (0..5_u8)
        .map(|count| least + f32::from(count) * step)
        .collect();
    assert!(places.is_sorted_by(|before, after| before < after));
    let count = (MAX_SLIDER_END - least) / step;
    assert!((count - 4.0).abs() < 0.5, "{count}");
}
