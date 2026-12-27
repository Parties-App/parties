//! The user's own picture: from the sheet that asks where it comes from to the
//! square that is kept of it.

use super::super::effect::{ChosenPicture, Effect};
use super::super::files::NoPhoto;
use super::super::source::Sources;
use super::super::view::ViewState;
use super::{front, phone_camera};
use crate::commands::Command;
use crate::model::{OwnPictureMenu, PictureCrop};
use crate::msg;

pub(super) fn route(
    view: &mut ViewState,
    sources: &Sources,
    command: &Command,
    now_ms: i64,
) -> Vec<Effect> {
    match command {
        Command::OpenOwnPictureMenu => {
            view.close_menus();
            view.own_picture_menu = Some(if view.crop.is_some() {
                OwnPictureMenu::Another
            } else {
                OwnPictureMenu::New
            });
            Vec::new()
        }
        // The shell has the photo taken; the dialog that adjusts it opens once
        // it was read, or shows it in place of the one it has.
        Command::TakePicture => {
            view.own_picture_menu = None;
            if view.crop.is_none() {
                view.picture_for_party = false;
            }
            let mut effects = phone_camera::makes_way(view, sources, now_ms);
            effects.push(Effect::TakePicture);
            effects
        }
        // The same with a file the user chooses.
        Command::ChangePicture => {
            view.open_menu = None;
            view.picture_for_party = false;
            vec![Effect::ChoosePicture]
        }
        Command::ChooseAnotherPicture if view.crop.is_some() => vec![Effect::ChoosePicture],
        Command::RemovePicture if sources.client.picture.is_some() => vec![Effect::RemovePicture],
        // The dialog itself is the window's own while a picture is in it.
        Command::NudgeCropZoom(by) => {
            if let Some(crop) = view.crop.take() {
                let (zoom, center) = (crop.zoom.saturating_add(*by), crop.center);
                view.crop = Some(crop.at(zoom, center));
            }
            Vec::new()
        }
        Command::ResetCrop => {
            if let Some(crop) = view.crop.take() {
                let whole = PictureCrop::new(crop.source, (crop.width, crop.height));
                view.crop = Some(whole.for_party(crop.for_party));
            }
            Vec::new()
        }
        Command::SaveCrop => save(view, sources),
        Command::CancelCrop => {
            view.crop = None;
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// What is in the frame becomes the user's picture. The dialog closes at once;
/// a picture that cannot be kept is said in a notice.
fn save(view: &mut ViewState, sources: &Sources) -> Vec<Effect> {
    match view.crop.take() {
        // The picture of the party in front: its session sends it.
        Some(crop) if crop.for_party => match front(view, sources) {
            Some((_, session)) => vec![Effect::SavePartyPicture {
                session: session.key,
                crop: Box::new(crop),
            }],
            None => Vec::new(),
        },
        Some(crop) => vec![Effect::SavePicture(Box::new(crop))],
        None => Vec::new(),
    }
}

/// The shell handed over a picture, or none.
pub(super) fn chosen(
    view: &mut ViewState,
    chosen: Result<Option<ChosenPicture>, String>,
    now_ms: i64,
) -> Vec<Effect> {
    match chosen {
        Ok(Some((picture, size))) => {
            view.crop = Some(PictureCrop::new(picture, size).for_party(view.picture_for_party));
        }
        // The user chose nothing: what was open stays as it was.
        Ok(None) => {}
        Err(text) => view.failed(text, now_ms),
    }
    Vec::new()
}

/// The user wanted to take a photo and could not. What was open stays as it
/// was.
pub(super) fn no_photo(view: &mut ViewState, why: NoPhoto, now_ms: i64) -> Vec<Effect> {
    match why {
        NoPhoto::NotAllowed => view.own_picture_menu = Some(OwnPictureMenu::CameraRefused),
        NoPhoto::NotOpened => view.failed(msg::phone_photo_failed(), now_ms),
    }
    Vec::new()
}
