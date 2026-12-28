//! Which controls the bar of a stream has ([`controls`]), and where each of
//! them is in the window ([`ControlPlaces`]): the keyboard that is on one goes
//! on with it, or somewhere else once it is not there any more.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use lurq::{components::Row, core::ElementRef, node::Element};

use super::{Place, on_picture::OnPicture};
use crate::model::StreamView;

/// Side of a button of the bar.
pub(super) const BAR_BUTTON: f32 = 34.0;
/// The room between two controls of the large bar.
pub(super) const BAR_SPACING: f32 = 10.0;
/// The room from the ends of the large bar to its first and its last control.
pub(super) const BAR_ENDS: (f32, f32) = (14.0, 6.0);
/// The least the slider of the volume is, on a bar that is short.
pub(super) const VOLUME_LEAST: f32 = 56.0;
/// The speaker, with the room to its slider.
const SPEAKER: f32 = 16.0 + BAR_SPACING;

/// A control of the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::components) enum BarControl {
    Back,
    Mute,
    Volume,
    Camera,
    Diagnostics,
    OwnWindow,
    FullScreen,
}

impl BarControl {
    const ALL: [Self; 7] = [
        Self::Back,
        Self::Mute,
        Self::Volume,
        Self::Camera,
        Self::Diagnostics,
        Self::OwnWindow,
        Self::FullScreen,
    ];

    /// What it is known by in its bar.
    pub(super) const fn key(self) -> &'static str {
        match self {
            Self::Back => "back",
            Self::Mute => "mute",
            Self::Volume => "volume",
            Self::Camera => "camera",
            Self::Diagnostics => "diagnostics",
            Self::OwnWindow => "own-window",
            Self::FullScreen => "full-screen",
        }
    }
}

/// The controls in the bar of `view` on a picture of the size of `on`, from
/// the first to the last. None where there is no bar.
pub(super) fn controls(view: &StreamView, on: OnPicture, on_screen: bool) -> Vec<BarControl> {
    if !on.has_bar() {
        return Vec::new();
    }
    let has = on.controls();
    let mut buttons = Vec::with_capacity(3);
    if view.camera.is_some() {
        buttons.push(BarControl::Camera);
    }
    if has.diagnostics {
        buttons.push(BarControl::Diagnostics);
    }
    // A window of its own is not for a stream that fills the screen.
    if has.own_window && !on_screen {
        buttons.push(BarControl::OwnWindow);
    }
    let mut has_sound = true;
    if on.is_large() && !on_screen {
        // A window too small for one stream has no volume in it at all: the
        // buttons take the room. There they go one after the other, but for
        // the last.
        let button = BAR_SPACING + BAR_BUTTON;
        let room = on.width() - BAR_ENDS.0 - BAR_BUTTON - BAR_ENDS.1;
        let holds = |buttons: usize, sound: f32| room >= sound + (buttons + 1) as f32 * button;
        has_sound = holds(buttons.len(), BAR_SPACING + SPEAKER + VOLUME_LEAST);
        while !buttons.is_empty() && !holds(buttons.len(), BAR_SPACING) {
            buttons.remove(0);
        }
    }
    let mut all = Vec::with_capacity(BarControl::ALL.len());
    if has.back {
        all.push(BarControl::Back);
    }
    if has_sound {
        all.push(BarControl::Mute);
        if has.slider {
            all.push(BarControl::Volume);
        }
    }
    all.extend(buttons);
    all.push(BarControl::FullScreen);
    all
}

/// Those of `controls` the keyboard can be on: a stream without sound has
/// nothing for the two of the sound to act on.
pub(super) fn stops_in(controls: &[BarControl], view: &StreamView) -> Vec<BarControl> {
    let sound = [BarControl::Mute, BarControl::Volume];
    let stops = controls.iter().copied();
    stops
        .filter(|control| view.has_sound || !sound.contains(control))
        .collect()
}

/// Where the controls of one bar are drawn, and which of them has the focus.
#[derive(Clone)]
pub(in crate::components) struct ControlPlaces {
    places: [ElementRef; BarControl::ALL.len()],
    /// Told by the controls themselves. The toolkit does not say it of an
    /// element that listens to no focus, and of one that does only when the focus
    /// was asked for right there.
    focused: Arc<Mutex<Option<BarControl>>>,
}

impl ControlPlaces {
    pub(in crate::components) fn new() -> Self {
        Self {
            places: std::array::from_fn(|_| ElementRef::new()),
            focused: Arc::default(),
        }
    }

    pub(super) const fn of(&self, control: BarControl) -> &ElementRef {
        &self.places[control as usize]
    }

    /// The control that has the focus, of a press too.
    pub(in crate::components) fn focused(&self) -> Option<BarControl> {
        *self.focus()
    }

    fn focus(&self) -> MutexGuard<'_, Option<BarControl>> {
        self.focused.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn follow(&self, control: BarControl, row: Row) -> Row {
        let (came, left) = (self.clone(), self.clone());
        row.ref_element(self.of(control).clone())
            .on_focus(move || *came.focus() = Some(control))
            .on_blur(move || {
                left.focus().take_if(|focused| *focused == control);
            })
    }
}

/// `row` as the place of `control` in its bar. It is known by its name: it is
/// the same one, and keeps the keyboard, whatever stands before it and however
/// large the bar is.
pub(super) fn placed(place: Place<'_>, control: BarControl, row: Row) -> Row {
    let row = row.key(control.key());
    match place {
        Place::Window(window, _) => window.controls.follow(control, row),
        Place::Screen(_) => row,
    }
}

/// A place for `control`, which is `content`.
pub(super) fn slot(place: Place<'_>, control: BarControl, content: Element) -> Row {
    placed(place, control, Row::new().child(content))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        fixtures,
        model::{CameraInset, Corner},
    };

    /// The least and the greatest width of an alone stream's picture with so
    /// many controls, by the sizes of the design.
    #[test]
    fn a_window_too_small_for_one_stream_gives_the_sound_up_and_then_the_buttons() {
        let mut view = fixtures::glass_stream(&fixtures::Pictures::none())
            .watching
            .streams[0]
            .clone();
        view.camera = Some(CameraInset {
            hidden: false,
            corner: Corner::TopRight,
        });
        let has = |width: f32| controls(&view, OnPicture::alone((width, 400.0)), false);
        use BarControl::{Back, Camera, Diagnostics, FullScreen, Mute, OwnWindow, Volume};
        let whole = [
            Back,
            Mute,
            Volume,
            Camera,
            Diagnostics,
            OwnWindow,
            FullScreen,
        ];
        assert_eq!(has(346.0), whole);
        assert_eq!(
            has(345.0),
            [Back, Camera, Diagnostics, OwnWindow, FullScreen]
        );
        assert_eq!(
            has(264.0),
            [Back, Camera, Diagnostics, OwnWindow, FullScreen]
        );
        assert_eq!(has(263.0), [Back, Diagnostics, OwnWindow, FullScreen]);
        assert_eq!(has(219.0), [Back, OwnWindow, FullScreen]);
        assert_eq!(has(175.0), [Back, FullScreen]);
        assert_eq!(has(147.0), []);
    }
}
