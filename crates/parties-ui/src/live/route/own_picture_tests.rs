//! Where the user's picture comes from, on sources made by hand.

use super::super::effect::Outcome;
use super::super::files::NoPhoto;
use super::super::project::project;
use super::super::testing::{NOW, one_party};
use super::*;
use crate::model::{Dialog, Layer, OwnPictureMenu, Picture, PictureCrop, ToastKind, WayOut};

struct Window {
    view: ViewState,
    sources: Sources,
}

impl Window {
    fn new() -> Self {
        Self {
            view: ViewState::new(true, "Mila"),
            sources: one_party(),
        }
    }

    /// With this picture being adjusted.
    fn adjusting(picture: &[u8]) -> Self {
        let mut window = Self::new();
        window.view.crop = Some(crop(picture));
        window
    }

    fn go(&mut self, command: Command) -> Vec<Effect> {
        route(&mut self.view, &self.sources, command, NOW)
    }

    fn told(&mut self, outcome: Outcome) {
        let asks = settle(&mut self.view, &self.sources, outcome, NOW);
        assert_eq!(asks, []);
    }

    fn state(&self) -> crate::model::ShellState {
        project(&self.sources, &self.view, NOW)
    }

    fn menu(&self) -> Option<OwnPictureMenu> {
        self.state().profile.picture_menu
    }

    fn notices(&self) -> Vec<(String, ToastKind)> {
        let toasts = self.state().toasts.into_iter();
        toasts.map(|toast| (toast.text, toast.kind)).collect()
    }
}

fn crop(picture: &[u8]) -> PictureCrop {
    PictureCrop::new(Picture::from_bytes(picture.to_vec()), (400, 300))
}

fn photo(picture: &[u8]) -> Outcome {
    let picture = Picture::from_bytes(picture.to_vec());
    Outcome::PictureChosen(Ok(Some((picture, (400, 300)))))
}

#[test]
fn the_sheet_is_a_menu_that_says_what_the_picture_is_for() {
    let mut window = Window::new();
    window.view.open_menu = Some(VoiceBlockMenu::Presence);
    assert_eq!(window.go(Command::OpenOwnPictureMenu), []);
    assert_eq!(window.menu(), Some(OwnPictureMenu::New));
    let state = window.state();
    assert_eq!(state.layers(), [Layer::OwnPictureMenu], "no other is open");
    assert_eq!(
        state.way_out(Layer::OwnPictureMenu),
        WayOut::Command(Command::CloseMenus)
    );
    window.go(Command::CloseMenus);
    assert_eq!(window.menu(), None);

    // Over a picture that is adjusted it brings another one, and leaving it
    // leaves that picture.
    let mut window = Window::adjusting(b"old");
    window.go(Command::OpenOwnPictureMenu);
    assert_eq!(window.menu(), Some(OwnPictureMenu::Another));
    let over = [Layer::OwnPictureMenu, Layer::Dialog(Dialog::Crop)];
    assert_eq!(window.state().layers(), over);
    window.go(Command::CloseMenus);
    assert_eq!(
        (window.menu(), window.view.crop),
        (None, Some(crop(b"old")))
    );
}

#[test]
fn a_photo_is_adjusted_as_a_chosen_picture_is_and_takes_the_place_of_the_old_one() {
    let mut window = Window::new();
    // The picture chosen before was one for the party.
    window.view.picture_for_party = true;
    window.go(Command::OpenOwnPictureMenu);
    assert_eq!(window.go(Command::TakePicture), [Effect::TakePicture]);
    assert_eq!((window.menu(), window.state().crop), (None, None));
    window.told(photo(b"first"));
    assert_eq!(window.state().crop, Some(crop(b"first")));

    window.go(Command::OpenOwnPictureMenu);
    assert_eq!(window.go(Command::TakePicture), [Effect::TakePicture]);
    assert_eq!(
        window.state().crop,
        Some(crop(b"first")),
        "until it is here"
    );
    window.told(photo(b"second"));
    assert_eq!(window.state().crop, Some(crop(b"second")));
    assert_eq!(window.notices(), []);
}

/// What there was before stays, and each says no more than helps.
#[test]
fn no_photo_not_allowed_and_not_opened_are_three_things() {
    for before in [None, Some(b"old")] {
        let new = || before.map_or_else(Window::new, |old| Window::adjusting(old));
        let mut window = new();
        window.told(Outcome::PictureChosen(Ok(None)));
        assert_eq!((window.menu(), window.notices()), (None, vec![]));
        assert_eq!(window.view.crop, before.map(|old| crop(old)));

        let mut window = new();
        window.told(Outcome::NoPhoto(NoPhoto::NotAllowed));
        assert_eq!(window.menu(), Some(OwnPictureMenu::CameraRefused));
        assert_eq!(window.notices(), []);
        assert_eq!(window.view.crop, before.map(|old| crop(old)));

        let mut window = new();
        window.told(Outcome::NoPhoto(NoPhoto::NotOpened));
        let said = "The camera of your phone could not be opened. Try again, or choose a photo.";
        assert_eq!(window.notices(), [(said.to_owned(), ToastKind::Failed)]);
        assert_eq!(window.menu(), None);
        assert_eq!(window.view.crop, before.map(|old| crop(old)));
    }
}

/// The settings are the shell's; the sheet that leads to them goes.
#[test]
fn both_ways_out_of_the_sheet_that_says_why_close_it() {
    for command in [Command::OpenPhoneSettings, Command::CloseMenus] {
        let mut window = Window::new();
        window.told(Outcome::NoPhoto(NoPhoto::NotAllowed));
        assert_eq!(window.go(command), []);
        assert_eq!(window.menu(), None);
    }
}
