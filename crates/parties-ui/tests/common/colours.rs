//! How colours look on each other.

use lurq::node::color::Color;

/// A colour with the light mixed as the renderer mixes it, in the values of
/// the screen and not of the light.
pub type Rgb = [f32; 3];

/// What is seen of `under` with `color` on it.
pub fn over(color: [f32; 4], under: Rgb) -> Rgb {
    std::array::from_fn(|at| color[at] * color[3] + under[at] * (1.0 - color[3]))
}

pub fn rgba(color: Color) -> [f32; 4] {
    [color.r(), color.g(), color.b(), color.a()].map(|value| f32::from(value) / 255.0)
}

pub fn luminance(color: Rgb) -> f32 {
    let [red, green, blue] = color.map(|value| {
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

/// How well one is seen on the other, as WCAG 2.2 measures it: from 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
