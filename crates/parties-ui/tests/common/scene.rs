//! Where things of a scene are drawn, told by the colours they are painted in.

use std::time::Duration;

use lurq::{
    app::events::MouseButton,
    layout::quad::{Quad, QuadContent},
};

use super::page::PageHarness;

/// What is drawn in one colour: where its middle is, how large it is on the
/// screen, how far it is turned and how much of it is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub degrees: f32,
    pub opacity: f32,
    /// How much of it is seen, as a whole and in its colour.
    pub seen: f32,
}

impl Drawn {
    pub fn of(quad: &Quad) -> Self {
        let to = quad.transform;
        let (x, y) = (quad.width / 2.0, quad.height / 2.0);
        let scale = to.a.hypot(to.b);
        let of_colour = match quad.content {
            QuadContent::Rect { color, .. } => f32::from(color.a()) / 255.0,
            _ => 1.0,
        };
        Self {
            x: quad.x + to.a * x + to.c * y,
            y: quad.y + to.b * x + to.d * y,
            width: quad.width * scale,
            height: quad.height * scale,
            scale,
            degrees: to.b.atan2(to.a).to_degrees(),
            opacity: quad.opacity,
            seen: quad.opacity * of_colour,
        }
    }

    /// Whether its middle is there, to half a pixel.
    #[track_caller]
    pub fn is_at(&self, x: f32, y: f32) {
        let off = (self.x - x).hypot(self.y - y);
        assert!(off < 0.5, "{self:?} is not at {x} {y}");
    }
}

impl PageHarness {
    /// All that is drawn in this colour, in the order it is drawn in.
    pub fn all_in(&mut self, rgb: [u8; 3]) -> Vec<Drawn> {
        let is_it = |quad: &&Quad| match quad.content {
            QuadContent::Rect { color, .. } => [color.r(), color.g(), color.b()] == rgb,
            _ => false,
        };
        let quads = self.quads();
        quads.iter().filter(is_it).map(Drawn::of).collect()
    }

    #[track_caller]
    pub fn drawn_in(&mut self, rgb: [u8; 3]) -> Drawn {
        let all = self.all_in(rgb);
        assert_eq!(all.len(), 1, "{rgb:?}: {all:?}");
        all[0]
    }

    pub fn press_at(&mut self, (x, y): (f32, f32)) {
        self.tree.mouse_move(x, y);
        self.tree.mouse_down(x, y, MouseButton::Left);
        self.tree.mouse_up(x, y, MouseButton::Left);
        self.pass();
    }

    /// Time goes by in pictures of 10 ms, as in a window that draws all the time.
    pub fn play(&mut self, millis: u64) {
        let pictures = millis / 10;
        for _ in 0..pictures {
            self.advance(10);
        }
        let rest = Duration::from_millis(millis - pictures * 10);
        self.advance(u64::try_from(rest.as_millis()).expect("less than 10"));
    }
}
