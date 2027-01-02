//! What a host gives a live core and asks of it.

use std::sync::Arc;

use parties_core::PageSound;

use super::{ChooseFiles, ReadLicences, authenticator, updates, video};
use crate::Command;
#[cfg(doc)]
use crate::live::LiveCore;
use crate::model::{HotkeyAction, KeyReader};
use crate::view_model::Abilities;
#[cfg(doc)]
use crate::view_model::ShellModel;

/// Which thread gives the view model its state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ApplyOn {
    /// The driver, on a thread of the runtime, as soon as something
    /// changed. lurq wakes the window by itself.
    #[default]
    Driver,
    /// The window's thread, in [`LiveCore::pump`]. The driver only calls
    /// [`LiveOptions::wake`].
    Pump,
}

/// What a host is told after every turn.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Puts a text on the clipboard.
pub type Clipboard = Arc<dyn Fn(&str) + Send + Sync>;

/// Opens an address in the browser of the system, and says whether it did.
/// It is given nothing but one `http` or `https` address
/// ([`parties_proto::links::is_link`]), on a thread that may wait.
pub type OpenLink = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// Makes the window fill the screen it is on (`true`), or brings it back
/// to the place, the size and the state it had (`false`).
pub type FullScreen = Arc<dyn Fn(bool) + Send + Sync>;

/// Plays a sound that the page of a plugin asks for, now or not at all: it waits
/// for nothing. It asks [`PageSound::is_wanted`] right before the sound begins.
pub type PlaysSound = Arc<dyn Fn(PageSound) + Send + Sync>;

/// Is shown every command of the user before it is routed, on the thread
/// it was sent from (the window's). It changes nothing of the command.
pub type Observer = Arc<dyn Fn(&Command) + Send + Sync>;

/// How a live core is set up.
#[derive(Clone, Default)]
pub struct LiveOptions {
    /// Which thread gives the view model its state.
    pub apply: ApplyOn,
    /// Called after every turn, from the thread the turn ran on. With
    /// [`ApplyOn::Pump`] it must make the window's thread call
    /// [`LiveCore::pump`].
    pub wake: Option<Wake>,
    /// Puts a text on the clipboard. The engine's platform has no clipboard
    /// yet; without this the "copy" commands do nothing.
    pub clipboard: Option<Clipboard>,
    /// Opens the links of messages. Without it a press on one shows the
    /// notice that the link could not be opened.
    pub open_link: Option<OpenLink>,
    /// Sees every command of the user before it is routed. It is how the
    /// shell answers the commands that are its own to carry out: the file
    /// dialogs, the logs folder, the capture of a shortcut, the switch
    /// that starts the client with the system. What it has to say
    /// afterwards it says with [`LiveCore::notice`].
    pub observe: Option<Observer>,
    /// Who reads the keys of the shortcuts, as the host knows it at the start.
    /// Where nobody does, the pages of the shortcuts and of the input mode say
    /// so from the first picture on.
    pub key_reader: KeyReader,
    /// What this client cannot do on its system, as the host knows it at the
    /// start: a shortcut for it has no row and is not in force. Where neither a
    /// screen nor a camera can be shared, nothing in the window begins a share
    /// ([`Abilities::shares`]).
    pub unavailable_actions: &'static [HotkeyAction],
    /// Asks the user for files. The engine's platform has no file dialogs
    /// yet; without this nothing can be attached, saved or chosen as a
    /// picture, and the phone offers none of it
    /// ([`ShellModel::picks_files`]).
    pub files: Option<ChooseFiles>,
    /// Whether the shell shows what happens as notifications of the system.
    /// The core only tells the view of it, which offers no choices about
    /// them where there are none ([`ShellModel::notifies`]).
    pub notifies: bool,
    /// Whether the device has a camera that can be shared, as the host found
    /// it at the start. The core only tells the view of it
    /// ([`ShellModel::sends_camera`]).
    pub sends_camera: bool,
    /// Whether [`Self::files`] answers
    /// [`FileRequest::Photo`](super::FileRequest::Photo), as the host found it
    /// at the start: the device has a camera, and something that takes a photo
    /// with it. Without `files` it means nothing
    /// ([`ShellModel::takes_photos`]).
    pub takes_photos: bool,
    /// Whether the host is a phone, whose user turns their camera on in
    /// another way than at a desk: they see their own picture in the camera
    /// menu first, can turn the camera around while it is on, and it goes off
    /// when the window is not shown any more ([`LiveCore::set_shown`]).
    pub phone_camera: bool,
    /// Told when the stream on show is to fill the screen, and when it is
    /// to go back into the window: by the user (the button of the stream,
    /// Escape), or because the stream ended, the user was moved, the room
    /// was left. Only when that changed, never twice the same. The window
    /// on the screen is the shell's; the view model already draws the
    /// stream alone ([`ShellModel::full_screen`]). Called inside a
    /// turn, from whichever thread ran it: it must not wait, and must not
    /// send a command. Without it the stream fills the window, at the
    /// size the window has.
    pub full_screen: Option<FullScreen>,
    /// Plays the sounds of the page of an activity. Whether and how loud they
    /// are heard is for the host, as it is with the sounds of its own. Without it
    /// nothing is heard of a page.
    pub page_sounds: Option<PlaysSound>,
    /// The updater of the shell, in a client that has one
    /// ([`LiveCore::set_updater`]).
    pub updater: Option<Arc<dyn updates::Updater>>,
    /// The languages the system asks for, as tags ("de-AT"), best first:
    /// what the window is shown in until the user chooses another. With
    /// none it is English.
    pub languages: Vec<String>,
    /// The passkeys and the security keys of the system
    /// ([`authenticator`]). Without it a key cannot be kept in a passkey
    /// or on a hardware key, and the dialog that is asked for one says
    /// that this build has no way to.
    pub authenticator: Option<Arc<dyn authenticator::Authenticator>>,
    /// Hands the toolkit the textures of a hardware decoder that leaves
    /// its pictures on the graphics card ([`video`]). It takes raw
    /// handles, so it belongs to a host that may be `unsafe`. The default
    /// has watched streams come in memory.
    pub card: video::CardOpener,
    /// Hands over the licences of what others made, which are in the package
    /// of the application ([`licences`](super::licences)). Without it no page
    /// leads to them.
    pub licences: Option<ReadLicences>,
}

impl LiveOptions {
    /// Whether anything can be shared. Music goes with the pictures: where this
    /// client captures none of a system, it captures no sound of it either.
    pub(super) fn shares(&self) -> bool {
        ![HotkeyAction::ToggleScreenShare, HotkeyAction::ToggleCamera]
            .iter()
            .all(|share| self.unavailable_actions.contains(share))
    }

    /// What a view may offer with them.
    pub(super) fn abilities(&self) -> Abilities {
        Abilities {
            copies_texts: self.clipboard.is_some(),
            picks_files: self.files.is_some(),
            notifies: self.notifies,
            shares: self.shares(),
            sends_camera: self.sends_camera,
            takes_photos: self.takes_photos && self.files.is_some(),
        }
    }
}

impl core::fmt::Debug for LiveOptions {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("LiveOptions")
            .field("apply", &self.apply)
            .field("wake", &self.wake.is_some())
            .field("clipboard", &self.clipboard.is_some())
            .field("open_link", &self.open_link.is_some())
            .field("observe", &self.observe.is_some())
            .field("key_reader", &self.key_reader)
            .field("unavailable_actions", &self.unavailable_actions)
            .field("files", &self.files.is_some())
            .field("notifies", &self.notifies)
            .field("sends_camera", &self.sends_camera)
            .field("takes_photos", &self.takes_photos)
            .field("phone_camera", &self.phone_camera)
            .field("full_screen", &self.full_screen.is_some())
            .field("page_sounds", &self.page_sounds.is_some())
            .field("updater", &self.updater.is_some())
            .field("authenticator", &self.authenticator.is_some())
            .field("card", &self.card)
            .field("licences", &self.licences.is_some())
            .finish()
    }
}
