//! Brings what a plugin reckoned into what a page may have. A page that breaks
//! a rule is not shown, and with the tenth the user loses it: for a number
//! that is a little too large, or a name that is a little too long, that is
//! too much. What this cannot mend is the page as a whole: 2,000 nodes, 32 in
//! each other, no scene in a scene, 256 KiB of texts, 2,000 members and 64
//! given pictures. Nor does it mend what only the author writes, such as the
//! name of a symbol: a test fails with it, and says why.
//!
//! The numbers are those of `crates/parties-plugin-api/wit/client.wit`. A test
//! below holds them to the ones a client checks with.

use parties_proto::links::is_link;
use parties_proto::plugins::page::check_picture_name;

use crate::text::{Text, cut, mend as mend_text, mend_time};
use crate::wit::client::parties::plugin::ui::{
    Element, Entrance, Fill, Label, Length, Picture, Place, ProgressValue, Slider, Style, TextAlign,
};

const MAX_TEXT_CHARS: usize = 1000;
const MAX_FIELD_CHARS: u16 = 1024;
const MAX_LINK_LEN: usize = 2048;
const MAX_MEASURE: f32 = 16_384.0;
const MAX_DEGREES: f32 = 36_000.0;
const MAX_SCALE: f32 = 100.0;
const MAX_SHARE: f32 = 1000.0;
const MAX_SLIDER_END: f32 = 1e9;
const MIN_SLIDER_STEP: f32 = 0.001;
/// How many steps there are at most from 0 to the end of a slider that is
/// further from it.
const MAX_SLIDER_STEPS: f32 = 1_048_576.0;

/// A number within both ends, and the nearer end for one outside. What is no
/// number becomes `or`.
fn within(value: &mut f32, least: f32, most: f32, or: f32) {
    *value = if value.is_nan() {
        or
    } else {
        value.clamp(least, most)
    };
}

fn measure(value: &mut f32) {
    within(value, 0.0, MAX_MEASURE, 0.0);
}

pub(super) fn mend_name(name: &mut Text) {
    mend_text(name, MAX_TEXT_CHARS);
}

pub(super) fn mend_element(element: &mut Element) {
    mend_what_others_wrote(element);
    let text = match element {
        Element::Text(label) => &mut label.text,
        Element::Button(button) => &mut button.label,
        Element::TextField(field) => {
            field.most = field.most.clamp(1, MAX_FIELD_CHARS);
            cut(&mut field.value, field.most.into());
            &mut field.label
        }
        Element::Slider(slider) => {
            mend_slider(slider);
            &mut slider.label
        }
        Element::Toggle(toggle) => &mut toggle.label,
        Element::Progress(progress) => {
            match &mut progress.value {
                ProgressValue::Fixed(share) => within(share, 0.0, 1.0, 0.0),
                ProgressValue::Timed(time) | ProgressValue::Left(time) => mend_time(time),
            }
            &mut progress.label
        }
        Element::Link(link) => &mut link.label,
        Element::Scene(size) => {
            within(&mut size.width, 1.0, MAX_MEASURE, 1.0);
            within(&mut size.height, 1.0, MAX_MEASURE, 1.0);
            return;
        }
        Element::Row
        | Element::Column
        | Element::Stack
        | Element::Scroll(_)
        | Element::Image(_)
        | Element::Icon(_)
        | Element::Avatar(_)
        | Element::Clock(_)
        | Element::Divider => return,
    };
    mend_text(text, MAX_TEXT_CHARS);
}

/// An address and the name of a given picture come with a track or a message,
/// from a service or a stranger. A link that leads nowhere is the text it has,
/// and a picture that cannot be there is the empty place it has.
fn mend_what_others_wrote(element: &mut Element) {
    let is_none = |picture: &Picture| match picture {
        Picture::Given(name) => check_picture_name(name).is_err(),
        // The author puts these into the package.
        Picture::Packed(_) => false,
    };
    match element {
        Element::Link(link) if link.url.len() > MAX_LINK_LEN || !is_link(&link.url) => {
            let text = std::mem::replace(&mut link.label, Text::Plain(String::new()));
            *element = Element::Text(Label {
                text,
                role: link.role,
                lines: 0,
                align: TextAlign::Start,
                said: false,
            });
        }
        Element::Image(picture) if is_none(picture) => *element = Element::Stack,
        Element::Button(button) => {
            button.face.take_if(|picture| is_none(picture));
        }
        _ => {}
    }
}

/// A slider without a length cannot be: this one cannot be moved then, and
/// stands at its beginning.
fn mend_slider(slider: &mut Slider) {
    within(&mut slider.least, -MAX_SLIDER_END, MAX_SLIDER_END, 0.0);
    within(&mut slider.most, -MAX_SLIDER_END, MAX_SLIDER_END, 0.0);
    let further = slider.least.abs().max(slider.most.abs());
    // So long that the next number behind the beginning is in between.
    let shortest = MIN_SLIDER_STEP.max(further * 2.0 * f32::EPSILON);
    let length = slider.most - slider.least;
    if length < shortest {
        slider.enabled = false;
        slider.value = slider.least;
        if slider.least < MAX_SLIDER_END / 2.0 {
            slider.most = slider.least + shortest.max(1.0);
        } else {
            slider.most = slider.least;
            slider.least -= shortest.max(1.0);
            slider.value = slider.least;
        }
    }
    within(&mut slider.value, slider.least, slider.most, slider.least);
    within(&mut slider.step, 0.0, MAX_SLIDER_END, 0.0);
    if slider.step > 0.0 {
        let further = slider.least.abs().max(slider.most.abs());
        slider.step = slider
            .step
            .max(MIN_SLIDER_STEP)
            .max(further / MAX_SLIDER_STEPS);
    }
}

pub(super) fn mend_style(style: &mut Style) {
    for length in [&mut style.width, &mut style.height] {
        match length {
            Length::Content => {}
            Length::Share(share) => within(share, 0.0, MAX_SHARE, 0.0),
            Length::Pixels(pixels) => measure(pixels),
        }
    }
    let (top, right, bottom, left) = &mut style.padding;
    let sides = [top, right, bottom, left];
    for value in sides.into_iter().chain([&mut style.gap, &mut style.radius]) {
        measure(value);
    }
    within(&mut style.opacity, 0.0, 1.0, 1.0);
    if let Some(Fill::Linear((degrees, ..))) = &mut style.fill {
        within(degrees, -MAX_DEGREES, MAX_DEGREES, 0.0);
    }
    if let Some(place) = &mut style.place {
        mend_place(place);
    }
    if let Some(Entrance { place, opacity }) = &mut style.entrance {
        within(opacity, 0.0, 1.0, 1.0);
        if let Some(place) = place {
            mend_place(place);
        }
    }
}

fn mend_place(place: &mut Place) {
    within(&mut place.x, -MAX_MEASURE, MAX_MEASURE, 0.0);
    within(&mut place.y, -MAX_MEASURE, MAX_MEASURE, 0.0);
    within(&mut place.degrees, -MAX_DEGREES, MAX_DEGREES, 0.0);
    within(&mut place.scale, 0.0, MAX_SCALE, 1.0);
}

#[cfg(test)]
#[path = "limits/tests.rs"]
mod tests;
