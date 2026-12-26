//! The camera menu: which camera is turned on.
//!
//! What a phone has besides, a picture of the user before anybody else sees it,
//! is in [`phone_camera`].

use parties_core::video::CameraSide;
use parties_core::{ShareKind as VideoKind, ShareSource, ShareTargets};

use super::video::{camera_settings, shown};
use super::{phone_camera, save, voice};
use crate::live::effect::Effect;
use crate::live::limits::MAX_SHARE_TARGETS;
use crate::live::source::Sources;
use crate::live::view::{CameraPick, CameraTarget, ViewState};
use crate::msg;

/// Puts the cameras the engine listed into the camera menu: the cameras of
/// the machine, or the test pattern a client without capture devices has
/// in their place. A camera that was listed before keeps its number, and
/// the choice stays on it while it is still there; else the choice goes to
/// the camera that was used last (`remembered`, the name the Video and
/// sharing page keeps), and without one to the first.
fn list_cameras(pick: &mut CameraPick, targets: &ShareTargets, remembered: Option<&str>) {
    let before = core::mem::take(&mut pick.targets);
    let mut last_id = pick.last_id;
    let mut listed: Vec<CameraTarget> = Vec::new();
    let mut add = |name: &str, side: Option<CameraSide>, source: ShareSource| {
        if listed.len() >= MAX_SHARE_TARGETS {
            return;
        }
        let id = before
            .iter()
            .find(|target| target.source == source)
            .map_or_else(
                || {
                    last_id = last_id.wrapping_add(1);
                    last_id
                },
                |target| target.id,
            );
        listed.push(CameraTarget {
            id,
            name: shown(name),
            side,
            source,
        });
    };
    for camera in &targets.cameras {
        add(
            &camera.name,
            camera.side,
            ShareSource::Camera {
                id: camera.id.clone(),
            },
        );
    }
    for target in &targets.synthetic {
        if target.pattern.kind == VideoKind::Camera {
            add(&target.name, None, ShareSource::Synthetic(target.pattern));
        }
    }
    pick.targets = listed;
    pick.last_id = last_id;
    pick.listed = true;
    if pick.chosen().is_none() {
        let remembered = remembered.map(shown);
        pick.selected = pick
            .targets
            .iter()
            .find(|target| Some(&target.name) == remembered.as_ref())
            .or_else(|| pick.targets.first())
            .map(|target| target.id);
    }
}

/// The engine listed the cameras: the menu takes them, while it is open.
pub(super) fn listed(
    view: &mut ViewState,
    sources: &Sources,
    targets: &ShareTargets,
) -> Vec<Effect> {
    let Some(pick) = &mut view.camera else {
        return Vec::new();
    };
    let remembered = sources.client.settings.video.camera_device.as_deref();
    list_cameras(pick, targets, remembered);
    phone_camera::listed(view, sources)
}

/// Chooses a camera of the menu.
pub(super) fn select(view: &mut ViewState, sources: &Sources, id: u32) -> Vec<Effect> {
    let Some(pick) = &mut view.camera else {
        return Vec::new();
    };
    if !pick.targets.iter().any(|target| target.id == id) {
        return Vec::new();
    }
    if view.own_camera.phone {
        return phone_camera::turn_picture(view, sources, id);
    }
    pick.selected = Some(id);
    Vec::new()
}

/// Looks again for the cameras of the machine.
pub(super) fn refresh(view: &mut ViewState) -> Vec<Effect> {
    if view.camera.is_none() {
        return Vec::new();
    }
    // The picture of a phone is asked for again with them.
    view.own_camera.picture_ends();
    vec![Effect::ListShareTargets]
}

/// "Start camera": the chosen camera becomes a stream of the room, in the
/// formats of the Video and sharing page, and is remembered as the camera
/// of that page. On a phone it is the one whose picture is on show.
pub(super) fn start(view: &mut ViewState, sources: &Sources, now_ms: i64) -> Vec<Effect> {
    let Some(pick) = &view.camera else {
        return Vec::new();
    };
    let Some((_, session)) = voice(view, sources) else {
        return Vec::new();
    };
    // No camera is chosen: the menu stays, and says that there is none.
    let Some(target) = pick.chosen() else {
        return Vec::new();
    };
    if !phone_camera::may_start(view) {
        return Vec::new();
    }
    // The row of the Stream menu stops a camera that is on; the menu was
    // open while one started some other way.
    if session.data.shares.contains(VideoKind::Camera) {
        view.camera = None;
        view.failed(msg::already_camera_on(), now_ms);
        return Vec::new();
    }
    let source = target.source.clone();
    // A camera of the machine is remembered by its name, as the page
    // keeps it; a test pattern is no device to remember.
    let mut effects = match &source {
        ShareSource::Camera { .. } => {
            let name = target.name.clone();
            save(sources, |settings| {
                settings.video.camera_device = Some(name);
            })
        }
        _ => Vec::new(),
    };
    view.camera = None;
    // The preview is not ended here: the engine takes its camera over.
    view.own_camera.picture_ends();
    effects.push(Effect::Share {
        session: session.key,
        source,
        settings: camera_settings(&sources.client.settings.video),
    });
    effects
}

#[cfg(test)]
mod tests {
    use parties_core::video::CameraTarget;
    use parties_core::{SyntheticPattern, SyntheticTarget};

    use super::*;
    use crate::live::limits::MAX_TARGET_TEXT_CHARS;

    #[test]
    fn the_camera_menu_lists_the_cameras_and_chooses_the_one_used_last() {
        let two = || ShareTargets {
            cameras: vec![
                CameraTarget::new("usb#cam".to_owned(), "Integrated camera".to_owned()),
                CameraTarget::new("usb#other".to_owned(), "USB\u{7} camera".to_owned()),
            ],
            ..ShareTargets::default()
        };
        let names = |pick: &CameraPick| -> Vec<String> {
            pick.targets
                .iter()
                .map(|target| target.name.clone())
                .collect()
        };
        // Nothing remembered: the first camera.
        let mut pick = CameraPick::default();
        assert!(!pick.listed);
        list_cameras(&mut pick, &two(), None);
        assert!(pick.listed);
        assert_eq!(names(&pick), ["Integrated camera", "USB camera"]);
        assert_eq!(
            pick.chosen().map(|target| &target.source),
            Some(&ShareSource::Camera {
                id: "usb#cam".to_owned()
            })
        );
        // The camera that was used last is the one chosen, by the name
        // the page keeps.
        let mut pick = CameraPick::default();
        list_cameras(&mut pick, &two(), Some("USB camera"));
        assert_eq!(
            pick.chosen().map(|target| target.name.as_str()),
            Some("USB camera")
        );
        // One that is not there any more chooses the first.
        let mut pick = CameraPick::default();
        list_cameras(&mut pick, &two(), Some("Gone camera"));
        assert_eq!(
            pick.chosen().map(|target| target.name.as_str()),
            Some("Integrated camera")
        );

        // Listed again, a camera keeps its number and the choice stays;
        // the remembered one does not take it back.
        let second = pick.targets[1].id;
        pick.selected = Some(second);
        let mut again = two();
        again.cameras.insert(
            0,
            CameraTarget::new("usb#new".to_owned(), "New camera".to_owned()),
        );
        list_cameras(&mut pick, &again, Some("Integrated camera"));
        assert_eq!(pick.selected, Some(second));
        assert_eq!(
            pick.chosen().map(|target| target.name.as_str()),
            Some("USB camera")
        );
        // The chosen camera was unplugged: the choice goes on.
        again.cameras.truncate(1);
        list_cameras(&mut pick, &again, None);
        assert_eq!(
            pick.chosen().map(|target| target.name.as_str()),
            Some("New camera")
        );

        // A machine without a camera: listed, and empty.
        let mut none = CameraPick::default();
        list_cameras(
            &mut none,
            &ShareTargets {
                cameras: Vec::new(),
                ..ShareTargets::default()
            },
            Some("Integrated camera"),
        );
        assert!(none.listed && none.targets.is_empty() && none.chosen().is_none());

        // A client without capture devices has a test pattern in place of
        // a camera, and only the one that stands for a camera.
        let mut patterns = CameraPick::default();
        let pattern = |kind| SyntheticTarget {
            name: "Pattern".to_owned(),
            pattern: SyntheticPattern {
                kind,
                width: 640,
                height: 360,
                fps: 30,
                detail: 0,
            },
        };
        list_cameras(
            &mut patterns,
            &ShareTargets {
                synthetic: vec![pattern(VideoKind::Screen), pattern(VideoKind::Camera)],
                ..ShareTargets::default()
            },
            None,
        );
        assert_eq!(patterns.targets.len(), 1);
        assert!(matches!(
            patterns.chosen().map(|target| &target.source),
            Some(ShareSource::Synthetic(pattern)) if pattern.kind == VideoKind::Camera
        ));

        // The list is bounded like the share dialog's.
        let mut many = CameraPick::default();
        list_cameras(
            &mut many,
            &ShareTargets {
                cameras: (0..1000)
                    .map(|id| CameraTarget::new(format!("cam#{id}"), "c".repeat(500)))
                    .collect(),
                ..ShareTargets::default()
            },
            None,
        );
        assert_eq!(many.targets.len(), MAX_SHARE_TARGETS);
        assert_eq!(many.targets[0].name.chars().count(), MAX_TARGET_TEXT_CHARS);
    }
}
