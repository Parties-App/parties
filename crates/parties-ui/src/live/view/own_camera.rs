//! What the window knows of the user's own camera on a phone. The rules are in
//! [`phone_camera`](super::super::route::own_camera).

use parties_core::ShareKind;

use super::{CameraPick, CameraTarget};
use crate::live::effect::Effect;
use crate::model::OwnPicture;

/// The camera of a phone, before it is sent and while it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnCameraView {
    /// The host is a phone
    /// ([`LiveOptions::phone_camera`](super::super::LiveOptions::phone_camera)).
    /// Nothing else here is used elsewhere.
    pub phone: bool,
    /// The cameras the camera menu listed last: what a camera that is on is
    /// turned with, when the menu is closed.
    pub known: Vec<CameraTarget>,
    /// Where the user's own picture in the camera menu stands.
    pub picture: OwnPicture,
    /// The camera of the menu whose picture was asked for.
    pub asked: Option<u32>,
    /// The camera of the menu whose picture was there before, until there is
    /// one of the other: the one that is gone back to.
    pub before: Option<u32>,
    /// The camera that is on is being turned.
    pub turning: bool,
    /// The camera goes off because the window was not shown any more, or for a
    /// photo of the user, and they were not told yet. It stays until no camera is sent, also when the
    /// window is back sooner.
    pub went_off: bool,
    /// The camera of the menu was given to a share that has not taken it over
    /// yet: the preview runs without a menu until then.
    pub handed_on: bool,
    /// What the driver was asked last to turn off, while the engine says that it
    /// is on.
    pub turning_off: Vec<Effect>,
    /// When it is asked for again.
    pub again_at: Option<i64>,
}

impl OwnCameraView {
    /// No picture is asked for any more.
    pub fn picture_ends(&mut self) {
        self.picture = OwnPicture::Off;
        self.asked = None;
        self.before = None;
    }

    /// Nobody runs `effect` (the queue of the driver is full). What was to be
    /// turned off is asked for again by itself ([`Self::again_at`]).
    pub fn not_asked(&mut self, camera: Option<&mut CameraPick>, effect: &Effect) {
        if !self.phone {
            return;
        }
        match effect {
            Effect::TurnCamera { .. } => self.turning = false,
            // Nobody takes the camera over: it goes off at once.
            Effect::Share { source, .. } if source.kind() == ShareKind::Camera => {
                self.handed_on = false;
                self.again_at = Some(0);
            }
            Effect::StartCameraPreview { .. } if camera.is_some() => {
                let before = self.before;
                self.picture_ends();
                self.picture = OwnPicture::Failed;
                // The one that was to be turned from runs on.
                if let (Some(before), Some(pick)) = (before, camera) {
                    pick.selected = Some(before);
                    self.asked = Some(before);
                    self.picture = OwnPicture::Running;
                }
            }
            Effect::ListShareTargets if camera.is_some() => self.picture = OwnPicture::Failed,
            _ => {}
        }
    }
}
