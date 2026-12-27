//! The user's own camera on a phone.
//!
//! - **Before it is sent** the camera menu shows the user their own picture: the
//!   engine's camera preview, which begins once the cameras are listed. Another
//!   camera of the menu takes its place, and one that does not open gives it
//!   back. "Start camera" hands the camera that runs on to the stream; every
//!   other way out of the menu releases it.
//! - **While it is sent** the camera can be turned to the other side of the
//!   phone, in the stream that runs, and the window draws its picture on every
//!   page.
//! - **When the window is not shown any more** the camera goes off and the voice
//!   goes on. It does not come back by itself; the user is told once, when they
//!   are back. What only covers the window does not count: the shell says which
//!   it is ([`LiveCore::set_shown`](crate::live::LiveCore::set_shown)).
//! - **When the user takes a photo of themselves** another application needs the
//!   camera. It goes off in the same way, and before that one is asked for.
//!
//! None of it happens where the host is no phone
//! ([`LiveOptions::phone_camera`](crate::live::LiveOptions::phone_camera)).

use parties_core::video::{CameraSide, SourceError, SourceKind};
use parties_core::{
    Camera, CameraPreviewState, ShareEnd, ShareKind as VideoKind, SharePhase, ShareSource,
    VideoError,
};

use super::devices::{camera_preview_changed, video_page_in_view};
use super::{save, voice};
use crate::live::cameras;
use crate::live::effect::{Effect, ShownStream, StreamKey};
use crate::live::limits::CAMERA_OFF_AGAIN;
use crate::live::source::{SessionKey, SessionSource, Sources};
use crate::live::view::{CameraPick, CameraTarget, ViewState};
use crate::model::{self, OwnCamera, OwnPicture};
use crate::msg;

/// Whether the camera menu shows the user their own picture.
const fn shows_picture(view: &ViewState) -> bool {
    view.own_camera.phone && view.camera.is_some()
}

/// Whether "Start camera" does something: on a phone the user sees first what
/// everyone will.
pub(super) fn may_start(view: &ViewState) -> bool {
    !view.own_camera.phone || view.own_camera.picture == OwnPicture::Running
}

/// The menu has its cameras: the picture of the chosen one begins, unless it is
/// there already.
pub(super) fn listed(view: &mut ViewState, sources: &Sources) -> Vec<Effect> {
    if !shows_picture(view) {
        return Vec::new();
    }
    if let Some(pick) = &view.camera {
        view.own_camera.known.clone_from(&pick.targets);
    }
    show(view, sources)
}

/// Asks for the picture of the chosen camera.
fn show(view: &mut ViewState, sources: &Sources) -> Vec<Effect> {
    let own = &mut view.own_camera;
    let Some(chosen) = view.camera.as_ref().and_then(CameraPick::chosen) else {
        own.picture = OwnPicture::Failed;
        return Vec::new();
    };
    if own.asked == Some(chosen.id) {
        return Vec::new();
    }
    own.asked = Some(chosen.id);
    own.picture = OwnPicture::Starting;
    let camera = Camera {
        name: chosen.name.clone(),
        source: chosen.source.clone(),
        // What the camera is asked for is what its stream asks for: only so can
        // it go on running from the one into the other.
        modes: Vec::new(),
    };
    vec![Effect::StartCameraPreview {
        format: cameras::preview_format(&camera, &sources.client.settings.video),
        camera: Box::new(camera),
    }]
}

/// The menu goes on with another of its cameras. One at a time: while one is
/// being turned to, a press does nothing.
pub(super) fn turn_picture(view: &mut ViewState, sources: &Sources, id: u32) -> Vec<Effect> {
    let own = &mut view.own_camera;
    let Some(pick) = &mut view.camera else {
        return Vec::new();
    };
    if own.before.is_some() || pick.selected == Some(id) {
        return Vec::new();
    }
    if own.picture == OwnPicture::Running {
        own.before = pick.selected;
    }
    pick.selected = Some(id);
    show(view, sources)
}

/// What the engine says of the camera preview: in the camera menu of a phone it
/// is the user's own picture, everywhere else that of the Video and sharing page.
pub fn camera_preview_said(
    view: &mut ViewState,
    sources: &Sources,
    before: &CameraPreviewState,
    now_ms: i64,
) -> Vec<Effect> {
    if !shows_picture(view) {
        // The picture that was handed on to a stream, or let go of with its menu.
        if view.own_camera.phone && !video_page_in_view(view) {
            return Vec::new();
        }
        return camera_preview_changed(view, before, &sources.camera_preview, now_ms);
    }
    match &sources.camera_preview {
        CameraPreviewState::Off | CameraPreviewState::Starting => Vec::new(),
        CameraPreviewState::Running => {
            view.own_camera.picture = OwnPicture::Running;
            view.own_camera.before = None;
            Vec::new()
        }
        CameraPreviewState::Failed(error) => failed(view, sources, error, now_ms),
    }
}

/// The engine did not start the preview at all. Whether it was that of the menu.
pub(super) fn picture_refused(
    view: &mut ViewState,
    sources: &Sources,
    error: &SourceError,
    now_ms: i64,
) -> Option<Vec<Effect>> {
    shows_picture(view).then(|| failed(view, sources, error, now_ms))
}

/// The camera of the menu did not open, or is gone.
fn failed(
    view: &mut ViewState,
    sources: &Sources,
    error: &SourceError,
    now_ms: i64,
) -> Vec<Effect> {
    let own = &mut view.own_camera;
    if let (Some(before), Some(pick)) = (own.before.take(), &mut view.camera) {
        // Back to the one that worked. When it does not any more, the menu says
        // so.
        pick.selected = Some(before);
        view.failed(msg::failed_turn_camera(), now_ms);
        return show(view, sources);
    }
    match error {
        // The user has only just said no: there is nothing to tell them.
        SourceError::NotAllowed(SourceKind::Camera) => view.camera = None,
        // Whoever looks after the phone may have said it: the settings are the
        // place for that too, and no other application has the camera.
        SourceError::NotAskedAgain(SourceKind::Camera)
        | SourceError::Disabled(SourceKind::Camera) => own.picture = OwnPicture::Refused,
        _ => own.picture = OwnPicture::Failed,
    }
    Vec::new()
}

/// The user's camera as a stream of the room of their voice.
fn sent<'a>(
    view: &ViewState,
    sources: &'a Sources,
) -> Option<(&'a SessionSource, &'a parties_core::Share)> {
    let (_, session) = voice(view, sources)?;
    Some((session, session.data.shares.get(VideoKind::Camera)?))
}

/// The camera of the other side than `camera`, if both are on one.
fn other_side<'a>(among: &'a [CameraTarget], camera: &CameraTarget) -> Option<&'a CameraTarget> {
    let side = camera.side?;
    among
        .iter()
        .find(|other| other.side.is_some_and(|theirs| theirs != side))
}

/// The camera that is on goes over to the other side of the phone.
pub(super) fn turn(view: &mut ViewState, sources: &Sources) -> Vec<Effect> {
    if view.own_camera.turning {
        return Vec::new();
    }
    let Some((session, share)) = sent(view, sources) else {
        return Vec::new();
    };
    if share.phase != SharePhase::Live {
        return Vec::new();
    }
    let known = &view.own_camera.known;
    let running = known.iter().find(|camera| camera.source == share.source);
    let Some(other) = running.and_then(|running| other_side(known, running)) else {
        return Vec::new();
    };
    let effect = Effect::TurnCamera {
        session: session.key,
        source: other.source.clone(),
    };
    view.own_camera.turning = true;
    vec![effect]
}

/// The camera that is on was turned to `source`, or could not be.
pub(super) fn turned(
    view: &mut ViewState,
    sources: &Sources,
    source: &ShareSource,
    result: Result<(), VideoError>,
    now_ms: i64,
) -> Vec<Effect> {
    view.own_camera.turning = false;
    match result {
        Ok(()) => {
            let mut known = view.own_camera.known.iter();
            let Some(camera) = known.find(|camera| camera.source == *source) else {
                return Vec::new();
            };
            save(sources, |settings| {
                settings.video.camera_device = Some(camera.name.clone());
            })
        }
        // It went off meanwhile: there is nothing to turn.
        Err(VideoError::Stopped | VideoError::NotSharing | VideoError::NoSuchSession) => Vec::new(),
        Err(_) => {
            view.failed(msg::failed_turn_camera(), now_ms);
            Vec::new()
        }
    }
}

/// The camera of the menu was given to a share: its preview runs on until the
/// engine has handed it over.
pub(super) fn handed_on(view: &mut ViewState) {
    view.own_camera.handed_on = view.own_camera.phone;
    view.own_camera.picture_ends();
}

/// The camera application is about to be opened: no camera of ours stays on, as
/// when the window is not shown any more.
pub(super) fn makes_way(view: &mut ViewState, sources: &Sources, now_ms: i64) -> Vec<Effect> {
    if !view.own_camera.phone {
        return Vec::new();
    }
    close_pictures(view);
    view.own_camera.went_off |= sending(sources).next().is_some();
    phone_camera_upkeep(view, sources, now_ms)
}

/// Nobody looks at a picture of the user's camera before it is sent.
fn close_pictures(view: &mut ViewState) {
    view.camera = None;
    view.camera_preview = false;
}

/// The sessions the user's camera is sent in, or is about to be.
fn sending(sources: &Sources) -> impl Iterator<Item = SessionKey> {
    let sessions = sources.sessions.iter();
    sessions
        .filter(|session| session.data.shares.contains(VideoKind::Camera))
        .map(|session| session.key)
}

/// What every turn keeps true, after everything else that may close the menu: no
/// camera is on that the user does not see. A picture ends with its menu, or the
/// page it is on, and the camera goes off with the window.
///
/// What is on is what the engine says, in each turn anew: a camera that is still
/// on is turned off again after [`CAMERA_OFF_AGAIN`], whatever became of the
/// first try.
pub fn phone_camera_upkeep(view: &mut ViewState, sources: &Sources, now_ms: i64) -> Vec<Effect> {
    if !view.own_camera.phone {
        return Vec::new();
    }
    if !view.shown {
        close_pictures(view);
    }
    let mut off = Vec::new();
    if preview_is_stray(view, sources) {
        off.push(Effect::StopCameraPreview);
    }
    off.extend(unseen_shares(view, sources, now_ms));

    let own = &mut view.own_camera;
    if off.is_empty() {
        own.turning_off.clear();
        own.again_at = None;
        return off;
    }
    let again = i64::try_from(CAMERA_OFF_AGAIN.as_millis()).unwrap_or(i64::MAX);
    // A clock that was set back does not put it off.
    let waits = |at: i64| at > now_ms && at.saturating_sub(now_ms) <= again;
    if own.turning_off == off && own.again_at.is_some_and(waits) {
        return Vec::new();
    }
    own.turning_off.clone_from(&off);
    own.again_at = Some(now_ms.saturating_add(again));
    off
}

/// Whether the preview runs, or is about to, and nobody looks at it.
fn preview_is_stray(view: &mut ViewState, sources: &Sources) -> bool {
    let runs = sources.camera_preview.active();
    let on_its_page = view.camera_preview && video_page_in_view(view);
    let own = &mut view.own_camera;
    own.handed_on &= runs;
    if view.camera.is_some() {
        if own.picture == OwnPicture::Off {
            own.picture = OwnPicture::Starting;
        }
        return false;
    }
    // Asked for, and the engine has not said so yet.
    let asked = own.asked.is_some();
    own.picture_ends();
    let seen = view.shown && (own.handed_on || on_its_page);
    asked || (runs && !seen)
}

/// The cameras that are sent and are to go off with the window, or for a photo.
/// The user hears of it when they are off and the window is there.
fn unseen_shares(view: &mut ViewState, sources: &Sources, now_ms: i64) -> Vec<Effect> {
    let sending: Vec<_> = sending(sources).collect();
    if sending.is_empty() {
        view.own_camera.turning = false;
        if view.shown && core::mem::take(&mut view.own_camera.went_off) {
            view.failed(msg::share_ended_camera(), now_ms);
        }
        return Vec::new();
    }
    view.own_camera.went_off |= !view.shown;
    if !view.own_camera.went_off {
        return Vec::new();
    }
    let kind = VideoKind::Camera;
    sending
        .into_iter()
        .map(|session| Effect::StopShare { session, kind })
        .collect()
}

/// A camera of a phone that ended without the user. Whether it is one that is
/// told of once and without a reason, as if this client had turned it off: the
/// system takes the camera away for another application, and may be quicker with
/// it than the window that is hidden, or than the photo that makes way.
pub(super) fn ended_by_itself(view: &mut ViewState, kind: VideoKind, reason: &ShareEnd) -> bool {
    if !view.own_camera.phone || kind != VideoKind::Camera {
        return false;
    }
    let taken = matches!(reason, ShareEnd::Source(SourceError::Closed(_)));
    view.own_camera.went_off |= taken || !view.shown;
    view.own_camera.went_off
}

/// The user's own camera as a stream the window draws, on a phone: it is on
/// their tile and beside their voice on every page.
pub(super) fn shown(view: &ViewState, sources: &Sources) -> Option<ShownStream> {
    if !view.own_camera.phone || !view.shown {
        return None;
    }
    let (session, share) = sent(view, sources)?;
    if share.phase != SharePhase::Live {
        return None;
    }
    Some(ShownStream {
        stream: StreamKey {
            session: session.key,
            track: share.track_id?,
        },
        owner: session.data.user_id,
        kind: VideoKind::Camera,
        own: true,
    })
}

/// The camera of a phone as the window shows it.
pub fn own_camera(view: &ViewState, sources: &Sources) -> OwnCamera {
    let own = &view.own_camera;
    if !own.phone {
        return OwnCamera::default();
    }
    let (on_show, turns) = if let Some(pick) = &view.camera {
        // The picture of the one before stays until there is one of the other.
        let id = own.before.or(pick.selected);
        let camera = pick.targets.iter().find(|camera| Some(camera.id) == id);
        (camera, true)
    } else if let Some((_, share)) = sent(view, sources) {
        let mut known = own.known.iter();
        let camera = known.find(|camera| camera.source == share.source);
        (camera, share.phase == SharePhase::Live)
    } else {
        (None, false)
    };
    let among = view
        .camera
        .as_ref()
        .map_or(&own.known, |pick| &pick.targets);
    OwnCamera {
        picture: own.picture,
        side: on_show.and_then(|camera| camera.side).map(side),
        other: on_show
            .filter(|_| turns)
            .and_then(|camera| other_side(among, camera))
            .map(|camera| camera.id),
        turning: own.turning || own.before.is_some(),
        handed_on: own.handed_on,
    }
}

const fn side(side: CameraSide) -> model::CameraSide {
    match side {
        CameraSide::Front => model::CameraSide::Front,
        CameraSide::Back => model::CameraSide::Back,
    }
}
