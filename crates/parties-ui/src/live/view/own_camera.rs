//! What the window knows of the user's own camera on a phone. The rules are in
//! [`phone_camera`](super::super::route::own_camera).

use super::CameraTarget;
use crate::model::OwnPicture;

/// The camera of a phone, before it is sent and while it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
    /// The camera was turned off because the window was not shown any more,
    /// and the user was not told yet.
    pub went_off: bool,
}

impl OwnCameraView {
    /// No picture is asked for any more.
    pub fn picture_ends(&mut self) {
        self.picture = OwnPicture::Off;
        self.asked = None;
        self.before = None;
    }
}
