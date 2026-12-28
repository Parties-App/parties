//! What takes the second half of a press that was in another window of the
//! client.
//!
//! "Bring it back" closes the window it is in, and "Pop out" opens one that may
//! lie over it: a second press right after lands in whatever window is there
//! then, on whichever button. This lies over that place of the window until no
//! such press can come any more, or the pointer went elsewhere
//! ([`ShellModel::pressed_elsewhere`]), and does nothing with it.

use lurq::{
    app::{component::Component, ctx::Ctx, events::MouseEvent},
    components::Row,
    node::{Element, color::Color},
};

use super::swallow_press;
use crate::view_model::{
    ShellModel,
    watched::{InWindow, SAME_PLACE_OF_A_FINGER},
};

pub(super) struct PressShield;

#[derive(Clone, PartialEq)]
pub(super) struct PressShieldProps {
    pub model: ShellModel,
    /// The window it is in.
    pub window: InWindow,
}

impl Component for PressShield {
    type Props = PressShieldProps;

    fn create(_ctx: &mut Ctx) -> Self {
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let PressShieldProps { model, window } = ctx.props::<PressShieldProps>().clone();
        let (to_edge, handle) = (SAME_PLACE_OF_A_FINGER, ctx.window());
        let (width, height) = (handle.logical_width(), handle.logical_height());
        // A window the press was nowhere near has nothing to do with it.
        let is_near = |&(x, y): &(f32, f32)| {
            let near = -to_edge..width + to_edge;
            near.contains(&x) && (-to_edge..height + to_edge).contains(&y)
        };
        // This is drawn again with every move of its window.
        model.window_stands(window, &handle);
        let place = model.pressed_elsewhere(window).filter(is_near);
        let Some((x, y)) = place else {
            return Row::new().width(0.0).height(0.0);
        };
        Row::new()
            .id("press-shield")
            .absolute(x - to_edge, y - to_edge, 2.0 * to_edge, 2.0 * to_edge)
            .background(Color::new(0, 0, 0, 0))
            .on_mouse_down(swallow_press)
            .on_click(|event: MouseEvent| event.stop_propagation())
    }
}
