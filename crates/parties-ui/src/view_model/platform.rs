//! What the platform under the window can do, as its owner says it once at the
//! start. No part of the state: nothing the user does changes it.

use lurq::core::Signal;

use super::{ShellModel, set_if_changed};
use crate::model::SettingsPage;

/// What a view may offer, because the platform can do it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Abilities {
    /// A command that copies a text puts it on a clipboard.
    pub copies_texts: bool,
    /// The user can choose a file of the device: to send it, or as a
    /// picture.
    pub picks_files: bool,
    /// What happens in a party can be shown as a notification of the system.
    pub notifies: bool,
    /// Something of the device can be shared into a room: a screen, a window
    /// or a camera.
    pub shares: bool,
    /// The device has a camera that can be shared into a room.
    pub sends_camera: bool,
    /// The user can take a photo as their picture.
    pub takes_photos: bool,
}

impl Abilities {
    /// A platform that can do all that one of a computer can. That one takes
    /// no photos.
    pub const ALL: Self = Self {
        copies_texts: true,
        picks_files: true,
        notifies: true,
        shares: true,
        sends_camera: true,
        takes_photos: false,
    };
}

/// Where a model keeps them. One is made without any.
pub(super) type Platform = Signal<Abilities>;

impl ShellModel {
    /// Whether a command that copies a text puts it on a clipboard. Where it
    /// does not, a view offers nothing that is only of use once copied.
    pub fn copies_texts(&self) -> bool {
        self.inner.platform.with(|platform| platform.copies_texts)
    }

    /// Whether the user can choose a file of the device. Where they cannot,
    /// a view offers nothing that begins with it.
    pub fn picks_files(&self) -> bool {
        self.inner.platform.with(|platform| platform.picks_files)
    }

    /// Whether anything can be shown as a notification of the system. Where
    /// it cannot, a view asks nothing about them.
    pub fn notifies(&self) -> bool {
        self.inner.platform.with(|platform| platform.notifies)
    }

    /// Whether the user can share anything. Where they cannot, the voice block
    /// has no Stream button.
    pub fn shares(&self) -> bool {
        self.inner.platform.with(|platform| platform.shares)
    }

    /// Whether the settings have `page`: the one of the video is about what the
    /// user shares and nothing else.
    pub fn has_settings_page(&self, page: SettingsPage) -> bool {
        page != SettingsPage::VideoAndSharing || self.shares()
    }

    /// Whether the user can turn a camera on. Where they cannot, a view of a
    /// phone has no button for it.
    pub fn sends_camera(&self) -> bool {
        self.inner.platform.with(|platform| platform.sends_camera)
    }

    /// Whether the user can take a photo as their picture. Where they cannot,
    /// what changes the picture asks for a file at once ([`Self::picks_files`]).
    pub fn takes_photos(&self) -> bool {
        self.inner.platform.with(|platform| platform.takes_photos)
    }

    /// Says what the platform can do.
    pub fn set_abilities(&self, abilities: Abilities) {
        set_if_changed(&self.inner.platform, abilities);
    }
}
