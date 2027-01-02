//! What takes the second half of a press that was in another window of the
//! client.
//!
//! "Bring it back" closes the window it is in, and "Pop out" opens one that may
//! lie over it: a second press right after lands in whatever window is there
//! then, on whichever button. This lies over that place of the window until no
//! such press can come any more, or the pointer went elsewhere
//! ([`ShellModel::pressed_elsewhere`]), and does nothing with it.
//!
//! The page of an activity has one of its own ([`PageShield`]), for the presses of the
//! client that bring it under the pointer.

use lurq::{
    app::{component::Component, ctx::Ctx, events::MouseEvent},
    components::{Row, Stack},
    core::{ElementRect, ElementRef, Signal},
    node::{Element, HitTestBehavior, color::Color},
};

use super::{surface::FILL, swallow_press};
use crate::view_model::{
    ShellModel, set_if_changed,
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
        let elsewhere = model.pressed_elsewhere(window);
        let left = || {
            model
                .pressed_on_whole_screen()
                .filter(|_| window == InWindow::Main)
        };
        let place = elsewhere.or_else(left).filter(is_near);
        match place {
            Some(place) => over(place).id("press-shield"),
            None => Row::new().width(0.0).height(0.0),
        }
    }
}

/// What lies over a place, as far around it as a second press may be, and takes the
/// presses there.
fn over((x, y): (f32, f32)) -> Row {
    let to_edge = SAME_PLACE_OF_A_FINGER;
    Row::new()
        .absolute(x - to_edge, y - to_edge, 2.0 * to_edge, 2.0 * to_edge)
        .background(Color::new(0, 0, 0, 0))
        .on_mouse_down(swallow_press)
        .on_click(|event: MouseEvent| event.stop_propagation())
}

/// Lies over all that a plugin draws, and takes what is the second half of a press the
/// client had at that place ([`ShellModel::pressed_before_page`]). Beside the page it
/// keeps nothing from anybody.
pub(super) struct PageShield {
    page: ElementRef,
    /// Where that is laid out.
    place: Signal<Option<ElementRect>>,
}

impl Component for PageShield {
    type Props = ShellModel;

    fn create(_ctx: &mut Ctx) -> Self {
        Self {
            page: ElementRef::new(),
            place: Signal::new(None),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let model = ctx.props::<ShellModel>().clone();
        let to = self.place.clone();
        self.page
            .observe_rect_before_paint(move |rect| set_if_changed(&to, Some(rect)));
        let pressed = model.pressed_before_page(|| ctx.window());
        let shield = pressed.and_then(|(x, y)| {
            let page = self.place.get()?;
            let (x, y) = (x - page.x, y - page.y);
            let is_on_it = (0.0..page.width).contains(&x) && (0.0..page.height).contains(&y);
            is_on_it.then(|| over((x, y)).id("page-press-shield"))
        });
        Stack::new()
            .ref_element(self.page.clone())
            .width(FILL)
            .height(FILL)
            .hit_test(HitTestBehavior::ContentOnly)
            .with_children(shield)
    }
}
