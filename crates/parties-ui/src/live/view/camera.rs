//! The cameras the window knows: those of the camera menu, and those of the
//! Video and sharing page.

use parties_core::video::CameraSide;
use parties_core::{Camera, ShareSource};

/// One camera the camera menu lists: a camera of the machine, or the test
/// pattern a client without capture devices has in its place. Its name is
/// what the system calls the device: shown, never interpreted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraTarget {
    /// The number the window knows it by. A camera that is listed again
    /// while the menu is open keeps its number, so that the choice stays
    /// on it.
    pub id: u32,
    pub name: String,
    /// Which side of a phone it is on, where that is known.
    pub side: Option<CameraSide>,
    /// What the engine is asked to share.
    pub source: ShareSource,
}

/// The camera menu while it is open: the cameras the engine listed, and
/// the one that will be turned on. The format of the camera is not here:
/// the menu shows, and changes, the two settings of the Video and sharing
/// page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CameraPick {
    /// The engine has answered. Until then the menu says that it is
    /// looking; after that an empty list means that there is no camera.
    pub listed: bool,
    /// The cameras, as the engine last listed them: at most
    /// [`MAX_SHARE_TARGETS`](super::super::limits::MAX_SHARE_TARGETS).
    pub targets: Vec<CameraTarget>,
    /// The number of the last camera that was given one.
    pub last_id: u32,
    /// The camera that will be turned on.
    pub selected: Option<u32>,
}

impl CameraPick {
    /// The camera that will be turned on, when it is one the menu lists.
    pub fn chosen(&self) -> Option<&CameraTarget> {
        let id = self.selected?;
        self.targets.iter().find(|target| target.id == id)
    }
}

/// The cameras the Video and sharing page chooses from, while the page is
/// in view: the engine lists them when the page comes into view and when
/// its list of cameras opens, and keeps no list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CameraList {
    /// The engine has answered. Until then the page says that it is
    /// looking; after that an empty list means that there is no camera.
    pub listed: bool,
    /// The cameras, as the engine last listed them, each with the modes
    /// it offers.
    pub cameras: Vec<Camera>,
}

impl CameraList {
    /// The camera the page is about: the one that was chosen last
    /// (`remembered`, the name the client database keeps), while it is
    /// there, else the first. `None` without a camera.
    pub fn chosen(&self, remembered: Option<&str>) -> Option<&Camera> {
        self.cameras
            .iter()
            .find(|camera| Some(camera.name.as_str()) == remembered)
            .or_else(|| self.cameras.first())
    }
}
