//! What holds the bar of controls of a stream in its place although the
//! pointer is gone or rests ([`Holding`]).

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::events::{KeyboardEvent, MouseEvent},
    components::Row,
    core::ElementRef,
};

/// Told when something begins to hold the bar (`true`) and when it ends.
pub(super) type Told = Arc<dyn Fn(bool) + Send + Sync>;

/// Follows the keyboard and the slider in the bar of controls, and tells
/// whoever draws the bar.
#[derive(Clone)]
pub(super) struct Holding {
    pub(super) bar: ElementRef,
    /// The keyboard was brought into the bar, as with Tab.
    ///
    /// The focus alone does not hold it, nor does one that shows its ring: a
    /// press leaves the focus on the slider, and the ring comes with the
    /// next key, whatever that key is for.
    keyboard: Told,
    /// The slider of the volume is held, wherever the pointer went with it.
    pub(super) slider: Told,
    /// The focus in the bar is what a press left there. It outlives the bar:
    /// one that comes back while it still fades has the focus it had.
    pressed: Arc<AtomicBool>,
}

impl Holding {
    pub(super) fn new(keyboard: Told, slider: Told) -> Self {
        Self {
            bar: ElementRef::new(),
            keyboard,
            slider,
            pressed: Arc::default(),
        }
    }

    /// The keyboard is about to come into the bar, by no press there.
    pub(super) fn entered(&self) {
        self.pressed.store(false, Ordering::Release);
    }

    /// `bar` as the bar of controls the keyboard is followed in.
    pub(super) fn follow(&self, bar: Row) -> Row {
        let place = self.bar.clone();
        let [came, moved, pressed, left] = std::array::from_fn(|_| Arc::clone(&self.keyboard));
        let [by_press, by_tab, press] = std::array::from_fn(|_| Arc::clone(&self.pressed));
        bar.ref_element(self.bar.clone())
            .on_focus(move || {
                let ringed = place.focus_visible_within_signal().get_untracked();
                if ringed && !by_press.load(Ordering::Acquire) {
                    came(true);
                }
            })
            // Every key is heard here, wherever the focus is.
            .on_key_down(move |event: KeyboardEvent| {
                if event.key == "Tab" {
                    by_tab.store(false, Ordering::Release);
                    if event.focus_within {
                        moved(true);
                    }
                }
            })
            .on_mouse_down_passive(move |_: MouseEvent| {
                press.store(true, Ordering::Release);
                pressed(false);
            })
            .on_blur(move || left(false))
    }
}
