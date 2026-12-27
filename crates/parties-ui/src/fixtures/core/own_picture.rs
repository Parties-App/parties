//! The user's own picture, as the fixture core answers for it. A fixture has no
//! files and no camera: the picture the user has is the one to adjust, or the
//! sample when they have none.

use super::{admin, close_menus, toast};
use crate::{
    commands::Command,
    fixtures::own_picture::{crop_of, sample_picture},
    model::{Avatar, OwnPictureMenu, PictureCrop, ShellState, ToastKind},
    msg,
};

pub(super) fn apply(state: &mut ShellState, command: &Command) {
    match command {
        Command::OpenOwnPictureMenu => {
            close_menus(state);
            state.profile.picture_menu = Some(if state.crop.is_some() {
                OwnPictureMenu::Another
            } else {
                OwnPictureMenu::New
            });
        }
        Command::TakePicture => {
            state.profile.picture_menu = None;
            if state.crop.is_some() {
                choose_another(state);
            } else {
                choose(state);
            }
        }
        Command::ChangePicture => {
            state.open_menu = None;
            choose(state);
        }
        Command::ChooseAnotherPicture => choose_another(state),
        Command::RemovePicture => {
            state.profile.picture = None;
            set_own_avatar(state, Avatar::monogram(&state.me.name));
        }
        Command::NudgeCropZoom(by) => {
            if let Some(crop) = state.crop.take() {
                let (zoom, center) = (crop.zoom.saturating_add(*by), crop.center);
                state.crop = Some(crop.at(zoom, center));
            }
        }
        Command::ResetCrop => {
            if let Some(crop) = state.crop.take() {
                let whole = PictureCrop::new(crop.source, (crop.width, crop.height));
                state.crop = Some(whole.for_party(crop.for_party));
            }
        }
        Command::SaveCrop => save_crop(state),
        Command::CancelCrop => state.crop = None,
        _ => {}
    }
}

fn choose(state: &mut ShellState) {
    let has = state.me.avatar.picture.clone();
    state.crop = Some(crop_of(has.unwrap_or_else(sample_picture)));
}

/// The other picture of the two a fixture has: the sample, or back to
/// the user's own.
fn choose_another(state: &mut ShellState) {
    let Some(crop) = &state.crop else {
        return;
    };
    let sample = sample_picture();
    let has = if crop.for_party {
        state.party.picture.clone()
    } else {
        state.me.avatar.picture.clone()
    };
    let other = if crop.source == sample {
        has.unwrap_or(sample)
    } else {
        sample
    };
    state.crop = Some(crop_of(other).for_party(crop.for_party));
}

/// The picture in the frame becomes the user's picture everywhere. A
/// fixture cuts no pixels: the avatar gets the whole file, which an
/// avatar draws from its middle.
fn save_crop(state: &mut ShellState) {
    let Some(crop) = state.crop.take() else {
        return;
    };
    if crop.for_party {
        admin::set_party_picture(state, Some(crop.source));
        toast(state, ToastKind::Done, msg::party_picture_saved());
        return;
    }
    let avatar = Avatar {
        initials: state.me.avatar.initials.clone(),
        picture: Some(crop.source),
    };
    set_own_avatar(state, avatar);
    state.profile.picture = Some(format!(
        "{side} \u{d7} {side}, PNG",
        side = PictureCrop::SAVED_SIDE
    ));
    toast(state, ToastKind::Done, msg::picture_saved());
}

/// Shows `avatar` wherever the user appears.
pub(super) fn set_own_avatar(state: &mut ShellState, avatar: Avatar) {
    let user = state.me.user;
    for member in state
        .voice_rooms
        .iter_mut()
        .flat_map(|room| &mut room.members)
    {
        if member.user == user {
            member.avatar = avatar.clone();
        }
    }
    for member in state
        .members
        .groups
        .iter_mut()
        .flat_map(|group| &mut group.members)
    {
        if member.user == user {
            member.avatar = avatar.clone();
        }
    }
    state.me.avatar = avatar;
}
