//! The screens, for where the window of a popped-out stream opens
//! ([`Desk`]).

use std::sync::Arc;

use lurq::app::window::WindowHandle;

use super::HoldShape;
use crate::model::{Desk, Monitor, PopOutPlace};

/// What the system says of the screens, in the units of a [`Desk`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screens {
    pub monitors: Vec<Monitor>,
    /// How many pixels the toolkit counts for a unit in the place it is given
    /// for a new window. It is 1 but on macOS, where it goes by the scaling of
    /// the screen the user works on, whichever the place is on.
    pub pixels: f32,
}

/// Asks the system for the screens as they are now, on the window's thread.
/// `None` when it cannot say.
pub type AskScreens = Arc<dyn Fn() -> Option<Screens> + Send + Sync>;

/// What the platform shell does for the windows of popped-out streams. Without
/// any of it they open and work, as far as the toolkit goes.
#[derive(Clone, Default)]
pub struct StreamWindows {
    /// Keeps each in the proportions of its picture while an edge is dragged.
    pub hold_shape: Option<HoldShape>,
    /// Without it the toolkit is asked. It knows the monitors as they were when
    /// the main window last came to the front, and no taskbar.
    pub screens: Option<AskScreens>,
}

impl StreamWindows {
    /// The screens now, for windows that open from `main`.
    pub(super) fn screens(&self, main: &WindowHandle) -> Screens {
        let told = self.screens.as_ref().and_then(|ask| ask());
        told.unwrap_or_else(|| as_the_toolkit_knows(main))
    }
}

fn as_the_toolkit_knows(main: &WindowHandle) -> Screens {
    let monitors = main.monitors().into_iter().map(|monitor| {
        let whole = PopOutPlace {
            x: monitor.x,
            y: monitor.y,
            width: monitor.width,
            height: monitor.height,
        };
        let whole = whole.on_the_desk(monitor.scale_factor);
        Monitor {
            whole,
            work: whole,
            scale: Desk::units(monitor.scale_factor),
            is_primary: monitor.is_primary,
        }
    });
    let scale = main.info().scale_factor.max(0.1);
    Screens {
        monitors: monitors.collect(),
        pixels: scale / Desk::units(scale),
    }
}
