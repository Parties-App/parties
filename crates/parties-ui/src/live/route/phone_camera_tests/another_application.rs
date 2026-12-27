//! Another application gets the camera: for a photo of the user, or because the
//! system gives it to that one.

use parties_core::ShareEnd;

use super::*;

#[test]
fn a_photo_of_the_user_takes_the_camera_out_of_the_room_first() {
    let mut phone = Phone::new();
    phone.sends();
    let effects = phone.turn(Command::TakePicture);
    assert_eq!(effects, [stopped(), Effect::TakePicture], "in this order");
    assert_eq!(phone.kept(Vec::new()), [], "it was asked for once");
    assert!(phone.notices().is_empty(), "it is still on");
    // One that stays on is turned off again, with the window there as well.
    assert_eq!(phone.due(), [stopped()]);
    phone.is_off();
    assert_eq!(phone.kept(Vec::new()), []);
    assert_eq!(phone.notices(), [msg::share_ended_camera()]);

    // The camera application, and back: nothing is said twice or comes back.
    for shown in [false, true] {
        phone.view.window_shown(shown, phone.now);
        assert_eq!(phone.kept(Vec::new()), []);
    }
    assert_eq!(phone.outcome(Outcome::PictureChosen(Ok(None))), []);
    assert_eq!(phone.notices(), [msg::share_ended_camera()]);

    // It is the user's to turn on again.
    phone.sends();
    assert_eq!(phone.kept(Vec::new()), []);
}

#[test]
fn a_photo_of_the_user_ends_their_picture_in_the_menu_too() {
    let mut phone = Phone::new();
    assert_eq!(phone.turn(Command::TakePicture), [Effect::TakePicture]);
    phone.sees_themselves();
    let effects = phone.turn(Command::TakePicture);
    assert_eq!(effects, [Effect::StopCameraPreview, Effect::TakePicture]);
    assert!(phone.view.camera.is_none());
    phone.preview_says(CameraPreviewState::Off);
    assert!(phone.notices().is_empty(), "nobody saw it but the user");
}

#[test]
fn a_camera_the_system_took_away_behind_the_window_is_told_of_once_too() {
    let mut phone = Phone::new();
    phone.sends();
    phone.view.shown = false;
    phone.is_off();
    let gone = SourceError::Closed(SourceKind::Camera);
    phone.outcome(Outcome::ShareEnded {
        kind: VideoKind::Camera,
        reason: ShareEnd::Source(gone),
    });
    assert!(phone.notices().is_empty());
    phone.view.shown = true;
    phone.kept(Vec::new());
    phone.kept(Vec::new());
    assert_eq!(phone.notices(), [msg::share_ended_camera()]);
}

/// Another application opened it before the window was hidden, or before it was
/// turned off for that one.
#[test]
fn a_camera_another_application_took_is_told_of_once_and_without_a_reason() {
    for before in [None, Some(Command::TakePicture)] {
        let mut phone = Phone::new();
        phone.sends();
        if let Some(command) = before {
            phone.turn(command);
        }
        phone.is_off();
        let gone = SourceError::Closed(SourceKind::Camera);
        phone.outcome(Outcome::ShareEnded {
            kind: VideoKind::Camera,
            reason: ShareEnd::Source(gone),
        });
        phone.kept(Vec::new());
        assert_eq!(phone.notices(), ["Your camera was turned off."]);
    }
    // One that broke says so.
    let mut phone = Phone::new();
    phone.sends();
    phone.is_off();
    phone.outcome(Outcome::ShareEnded {
        kind: VideoKind::Camera,
        reason: ShareEnd::Source(SourceError::DeviceLost),
    });
    let broke = "Your camera was turned off. The capture device was lost.";
    assert_eq!(phone.notices(), [broke]);
}
