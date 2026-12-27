//! The user's own camera on a phone, on sources made by hand.

use parties_core::video::{CameraSide, CameraTarget, SourceError, SourceKind};
use parties_core::{
    CameraPreviewState, ShareKind as VideoKind, SharePhase, ShareSource, ShareTargets, Table,
    VideoError,
};

use super::super::effect::Outcome;
use super::super::limits::{CAMERA_OFF_AGAIN, TOAST_LIFETIME};
use super::super::source::SessionKey;
use super::super::testing::{NOW, data, in_lobby, one_party};
use super::*;
use crate::model::{self, OwnPicture, StreamSource};

const FRONT: &str = "1";
const BACK: &str = "0";

fn camera(id: &str) -> ShareSource {
    ShareSource::Camera { id: id.to_owned() }
}

/// What a phone lists: the camera of each side, the front first.
fn both() -> ShareTargets {
    let camera = |id: &str, name: &str, side| CameraTarget {
        side: Some(side),
        ..CameraTarget::new(id.to_owned(), name.to_owned())
    };
    ShareTargets {
        cameras: vec![
            camera(FRONT, "Front camera", CameraSide::Front),
            camera(BACK, "Back camera", CameraSide::Back),
        ],
        ..ShareTargets::default()
    }
}

/// The window of a phone in a voice room, as the driver keeps it.
struct Phone {
    view: ViewState,
    sources: Sources,
    now: i64,
}

impl Phone {
    fn new() -> Self {
        let mut view = ViewState::new(true, "Mila");
        view.front = Some(1);
        view.view = View::Party(PartyId(1));
        view.own_camera.phone = true;
        let mut sources = one_party();
        in_lobby(data(&mut sources), Vec::new(), Vec::new());
        Self {
            view,
            sources,
            now: NOW,
        }
    }

    /// The end of a turn of the driver.
    fn kept(&mut self, mut effects: Vec<Effect>) -> Vec<Effect> {
        effects.extend(phone_camera_upkeep(&mut self.view, &self.sources, self.now));
        effects
    }

    fn turn(&mut self, command: Command) -> Vec<Effect> {
        let effects = route(&mut self.view, &self.sources, command, self.now);
        self.kept(effects)
    }

    fn outcome(&mut self, outcome: Outcome) -> Vec<Effect> {
        let effects = settle(&mut self.view, &self.sources, outcome, self.now);
        self.kept(effects)
    }

    fn preview_says(&mut self, state: CameraPreviewState) -> Vec<Effect> {
        let before = core::mem::replace(&mut self.sources.camera_preview, state);
        let effects = camera_preview_said(&mut self.view, &self.sources, &before, self.now);
        self.kept(effects)
    }

    /// The queue of the driver was full for all of `effects`.
    fn no_room_for(&mut self, effects: &[Effect]) {
        assert!(!effects.is_empty());
        self.view.not_asked(effects);
    }

    /// The next turn that the clock begins.
    fn due(&mut self) -> Vec<Effect> {
        let at = self.view.next_expiry().expect("a turn is due");
        assert!(at <= self.now + CAMERA_OFF_AGAIN.as_millis() as i64, "{at}");
        // One that is due already begins at once.
        self.now = at.max(self.now);
        self.kept(Vec::new())
    }

    fn preview_fails(&mut self, error: SourceError) -> Vec<Effect> {
        self.preview_says(CameraPreviewState::Failed(error))
    }

    fn own(&self) -> model::OwnCamera {
        own_camera(&self.view, &self.sources)
    }

    /// Opens the menu, and the picture of the camera at the front.
    fn sees_themselves(&mut self) {
        let asked = self.turn(Command::ToggleStream(StreamSource::Camera));
        assert_eq!(asked, [Effect::ListShareTargets]);
        assert_eq!(self.own().picture, OwnPicture::Starting);
        assert_eq!(
            previewed(&self.outcome(Outcome::ShareTargets(both()))),
            [FRONT]
        );
        assert_eq!(self.preview_says(CameraPreviewState::Starting), []);
        assert_eq!(self.preview_says(CameraPreviewState::Running), []);
        assert_eq!(self.own().picture, OwnPicture::Running);
    }

    /// The camera at the front is on, live in the room.
    fn sends(&mut self) {
        self.sees_themselves();
        self.turn(Command::StartCamera);
        self.is_live(FRONT);
        self.preview_says(CameraPreviewState::Off);
    }

    fn is_live(&mut self, id: &str) {
        in_lobby(
            data(&mut self.sources),
            vec![(VideoKind::Camera, TRACK)],
            Vec::new(),
        );
        let party = data(&mut self.sources);
        let on = party.shares.get(VideoKind::Camera);
        let mut share = parties_core::Share::clone(on.expect("it was put there"));
        share.source = camera(id);
        party.shares = [(VideoKind::Camera, share)].into_iter().collect();
    }

    /// The camera that is live is only on its way. Returns the shares as they
    /// were.
    fn is_starting(&mut self) -> Table<VideoKind, parties_core::Share> {
        let party = data(&mut self.sources);
        let live = party.shares.clone();
        let mut share = parties_core::Share::clone(live.get(VideoKind::Camera).expect("live"));
        share.phase = SharePhase::Starting;
        party.shares = [(VideoKind::Camera, share)].into_iter().collect();
        live
    }

    fn is_off(&mut self) {
        in_lobby(data(&mut self.sources), Vec::new(), Vec::new());
    }

    fn notices(&self) -> Vec<&str> {
        let toasts = self.view.toasts.iter();
        toasts.map(|entry| entry.toast.text.as_str()).collect()
    }
}

const SESSION: SessionKey = SessionKey(1);
const TRACK: u32 = 9;

/// The cameras the engine is asked for a picture of.
fn previewed(effects: &[Effect]) -> Vec<&str> {
    let previews = effects.iter().filter_map(|effect| match effect {
        Effect::StartCameraPreview { camera, .. } => match &camera.source {
            ShareSource::Camera { id } => Some(id.as_str()),
            _ => None,
        },
        _ => None,
    });
    previews.collect()
}

fn stopped() -> Effect {
    Effect::StopShare {
        session: SESSION,
        kind: VideoKind::Camera,
    }
}

fn the_other(phone: &Phone) -> Command {
    Command::SelectCamera(phone.own().other.expect("a camera on the other side"))
}

#[test]
fn the_picture_begins_with_the_menu_and_goes_on_into_the_stream() {
    let mut phone = Phone::new();
    // Nobody is shown what the user has not seen first.
    phone.turn(Command::ToggleStream(StreamSource::Camera));
    phone.outcome(Outcome::ShareTargets(both()));
    assert_eq!(phone.turn(Command::StartCamera), []);

    phone.preview_says(CameraPreviewState::Running);
    assert!(phone.own().is_mirrored());
    let effects = phone.turn(Command::StartCamera);
    let shared = effects
        .iter()
        .any(|effect| matches!(effect, Effect::Share { source, .. } if *source == camera(FRONT)));
    assert!(shared, "{effects:?}");
    // The engine takes the camera that runs over: it is not ended first.
    assert!(!effects.contains(&Effect::StopCameraPreview));
    assert_eq!(phone.own().picture, OwnPicture::Off);
    assert_eq!(phone.preview_says(CameraPreviewState::Off), []);
}

/// The camera is on between its two pictures too, and what is said of that ends
/// with the preview, whatever became of the share.
#[test]
fn a_camera_on_its_way_into_the_stream_is_on_until_the_preview_has_ended() {
    let mut phone = Phone::new();
    for ends in [
        "taken over",
        "refused",
        "left the room",
        "behind the window",
    ] {
        phone.sees_themselves();
        assert!(!phone.own().handed_on, "{ends}");
        phone.turn(Command::StartCamera);
        assert!(phone.own().handed_on, "{ends}");
        match ends {
            "taken over" => phone.is_live(FRONT),
            "left the room" => {
                phone.turn(Command::LeaveRoom);
            }
            "behind the window" => {
                phone.view.shown = false;
                assert_eq!(phone.kept(Vec::new()), [Effect::StopCameraPreview]);
            }
            _ => {}
        }
        phone.preview_says(CameraPreviewState::Off);
        assert!(!phone.own().handed_on, "{ends}");
        if ends == "refused" {
            phone.outcome(Outcome::VideoRefused {
                failed: msg::failed_turn_on_camera().to_owned(),
                error: VideoError::NotInRoom,
            });
            assert!(!phone.own().handed_on);
        }
        phone.view.shown = true;
        phone.is_off();
        phone.kept(Vec::new());
    }
    // Nobody takes it over: the driver had no room for the share.
    phone.sees_themselves();
    let share = phone.turn(Command::StartCamera);
    phone.no_room_for(&share);
    phone.kept(Vec::new());
    assert!(!phone.own().handed_on);
}

/// Whatever became of what was asked for: a camera nobody sees goes off.
#[test]
fn what_found_no_place_in_the_queue_leaves_no_camera_on() {
    // The end of the preview, twice.
    let mut phone = Phone::new();
    phone.sees_themselves();
    let mut off = phone.turn(Command::CloseCameraMenu);
    for _ in 0..2 {
        assert_eq!(off, [Effect::StopCameraPreview]);
        phone.no_room_for(&off);
        off = phone.due();
    }
    phone.preview_says(CameraPreviewState::Off);
    assert_eq!(phone.view.next_expiry(), None);

    // The share that was to take the camera over.
    phone.sees_themselves();
    let share = phone.turn(Command::StartCamera);
    phone.no_room_for(&share);
    assert_eq!(phone.due(), [Effect::StopCameraPreview]);
    phone.preview_says(CameraPreviewState::Off);

    // The end of the share, behind the window and with the window back.
    phone.sends();
    phone.view.shown = false;
    let off = phone.kept(Vec::new());
    phone.no_room_for(&off);
    phone.view.shown = true;
    assert_eq!(phone.due(), [stopped()]);
    phone.is_off();
    phone.kept(Vec::new());
    assert_eq!(phone.notices(), [msg::share_ended_camera()]);
}

#[test]
fn what_found_no_place_in_the_queue_does_not_turn_for_ever() {
    let mut phone = Phone::new();
    phone.sends();
    let turn = phone.turn(Command::TurnCamera);
    phone.no_room_for(&turn);
    assert!(!phone.own().turning);
    phone.is_off();
    phone.preview_says(CameraPreviewState::Off);

    // In the menu the camera that runs stays the one on show.
    phone.sees_themselves();
    let to_the_back = the_other(&phone);
    let start = phone.turn(to_the_back.clone());
    phone.no_room_for(&start);
    let own = phone.own();
    assert!(own.is_mirrored() && !own.turning && own.picture == OwnPicture::Running);
    assert_eq!(previewed(&phone.turn(to_the_back)), [BACK]);
    phone.turn(Command::CloseCameraMenu);
    phone.preview_says(CameraPreviewState::Off);

    // One that never ran: the menu says so, and "Try again" is there.
    let list = phone.turn(Command::ToggleStream(StreamSource::Camera));
    phone.no_room_for(&list);
    assert_eq!(phone.own().picture, OwnPicture::Failed);
    phone.turn(Command::RefreshCameras);
    let start = phone.outcome(Outcome::ShareTargets(both()));
    phone.no_room_for(&start);
    assert_eq!(phone.own().picture, OwnPicture::Failed);
}

/// The page Video and sharing has a preview of its own.
#[test]
fn the_preview_of_the_settings_goes_off_with_the_window_too() {
    let mut phone = Phone::new();
    phone.view.view = View::Settings;
    phone.view.settings_page = SettingsPage::VideoAndSharing;
    phone.view.camera_preview = true;
    assert_eq!(phone.preview_says(CameraPreviewState::Running), []);
    phone.view.shown = false;
    assert_eq!(phone.kept(Vec::new()), [Effect::StopCameraPreview]);
    assert!(!phone.view.camera_preview);
}

#[test]
fn a_menu_that_closes_lets_the_camera_go() {
    let mut phone = Phone::new();
    for close in [Command::CloseCameraMenu, Command::OpenPhoneSettings] {
        phone.sees_themselves();
        assert_eq!(phone.turn(close), [Effect::StopCameraPreview]);
        assert_eq!(phone.own().picture, OwnPicture::Off);
        phone.preview_says(CameraPreviewState::Off);
    }
    // And one the window was taken away from.
    phone.sees_themselves();
    phone.view.shown = false;
    assert_eq!(phone.kept(Vec::new()), [Effect::StopCameraPreview]);
    assert!(phone.view.camera.is_none());
    // Nothing was sent: there is nothing to say of it.
    phone.preview_says(CameraPreviewState::Off);
    phone.view.shown = true;
    assert_eq!(phone.kept(Vec::new()), []);
    assert!(phone.notices().is_empty());
}

#[test]
fn the_menu_turns_to_the_other_side_and_back_when_that_does_not_open() {
    let mut phone = Phone::new();
    phone.sees_themselves();
    let to_the_back = the_other(&phone);
    assert_eq!(previewed(&phone.turn(to_the_back.clone())), [BACK]);
    // Until there is a picture of the other, the one before is on show.
    let own = phone.own();
    assert!(own.turning && own.is_mirrored());
    assert_eq!(own.picture, OwnPicture::Starting);
    // One at a time.
    assert_eq!(phone.turn(to_the_back), []);
    phone.preview_says(CameraPreviewState::Starting);
    phone.preview_says(CameraPreviewState::Running);
    let own = phone.own();
    assert_eq!(
        (own.side, own.turning),
        (Some(model::CameraSide::Back), false)
    );

    let again = the_other(&phone);
    phone.turn(again);
    let effects = phone.preview_fails(SourceError::InUse(SourceKind::Camera));
    assert_eq!(previewed(&effects), [BACK]);
    assert_eq!(phone.notices(), [msg::failed_turn_camera()]);
    // The one it came back to does not open either: that is the answer.
    let effects = phone.preview_fails(SourceError::InUse(SourceKind::Camera));
    assert_eq!(effects, []);
    assert_eq!(phone.own().picture, OwnPicture::Failed);
}

#[test]
fn the_menu_tells_the_refusals_apart() {
    // Just now: the user knows, and the menu goes.
    let mut phone = Phone::new();
    phone.turn(Command::ToggleStream(StreamSource::Camera));
    phone.outcome(Outcome::ShareTargets(both()));
    phone.preview_fails(SourceError::NotAllowed(SourceKind::Camera));
    assert!(phone.view.camera.is_none() && phone.notices().is_empty());

    for (error, expected) in [
        (
            SourceError::NotAskedAgain(SourceKind::Camera),
            OwnPicture::Refused,
        ),
        (
            SourceError::Disabled(SourceKind::Camera),
            OwnPicture::Refused,
        ),
        (SourceError::InUse(SourceKind::Camera), OwnPicture::Failed),
        (SourceError::DeviceLost, OwnPicture::Failed),
    ] {
        phone.turn(Command::ToggleStream(StreamSource::Camera));
        phone.outcome(Outcome::ShareTargets(both()));
        phone.preview_fails(error);
        assert_eq!(phone.own().picture, expected);
        assert!(phone.notices().is_empty(), "the menu says it");
        // "Try again" looks for the cameras anew, and asks for the picture.
        assert_eq!(
            phone.turn(Command::RefreshCameras),
            [Effect::ListShareTargets]
        );
        assert_eq!(phone.own().picture, OwnPicture::Starting);
        assert_eq!(
            previewed(&phone.outcome(Outcome::ShareTargets(both()))),
            [FRONT]
        );
        phone.turn(Command::CloseCameraMenu);
        phone.preview_says(CameraPreviewState::Off);
    }
    // A phone without a camera.
    phone.turn(Command::ToggleStream(StreamSource::Camera));
    phone.outcome(Outcome::ShareTargets(ShareTargets::default()));
    assert_eq!(phone.own().picture, OwnPicture::Failed);
}

#[test]
fn a_camera_that_is_on_is_turned_in_its_stream() {
    let mut phone = Phone::new();
    phone.sends();
    assert!(phone.own().is_mirrored() && phone.own().other.is_some());
    let turned = |id| Effect::TurnCamera {
        session: SESSION,
        source: camera(id),
    };
    assert_eq!(phone.turn(Command::TurnCamera), [turned(BACK)]);
    assert!(phone.own().turning);
    assert_eq!(phone.turn(Command::TurnCamera), [], "one at a time");

    phone.is_live(BACK);
    let effects = phone.outcome(Outcome::CameraTurned {
        source: camera(BACK),
        result: Ok(()),
    });
    assert!(!effects.is_empty(), "it is the camera that was used last");
    let own = phone.own();
    assert_eq!(
        (own.side, own.turning),
        (Some(model::CameraSide::Back), false)
    );
    // One that is not live yet is not turned, and nothing offers it.
    let live = phone.is_starting();
    assert_eq!(phone.own().other, None);
    assert_eq!(phone.turn(Command::TurnCamera), []);
    data(&mut phone.sources).shares = live;

    assert_eq!(phone.turn(Command::TurnCamera), [turned(FRONT)]);
    phone.outcome(Outcome::CameraTurned {
        source: camera(FRONT),
        result: Err(VideoError::Source(SourceError::InUse(SourceKind::Camera))),
    });
    assert_eq!(phone.own().side, Some(model::CameraSide::Back));
    assert_eq!(phone.notices(), [msg::failed_turn_camera()]);
}

#[test]
fn the_camera_goes_off_with_the_window_and_the_user_is_told_once() {
    let mut phone = Phone::new();
    phone.sends();
    phone.view.shown = false;
    assert_eq!(phone.kept(Vec::new()), [stopped()]);
    assert_eq!(phone.kept(Vec::new()), [], "it was asked for once");
    phone.is_off();
    phone.kept(Vec::new());
    assert!(phone.notices().is_empty(), "nobody is there to read it");
    phone.view.shown = true;
    assert_eq!(phone.kept(Vec::new()), []);
    phone.kept(Vec::new());
    assert_eq!(phone.notices(), [msg::share_ended_camera()]);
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
        reason: parties_core::ShareEnd::Source(gone),
    });
    assert!(phone.notices().is_empty());
    phone.view.shown = true;
    phone.kept(Vec::new());
    phone.kept(Vec::new());
    assert_eq!(phone.notices(), [msg::share_ended_camera()]);
}

/// A minute away, with a notice that waited already.
#[test]
fn the_notice_of_the_camera_has_its_whole_time_when_the_user_is_back() {
    let mut phone = Phone::new();
    phone.sends();
    phone.view.window_shown(false, phone.now);
    phone.kept(Vec::new());
    phone.view.failed("before it", phone.now);
    phone.is_off();
    phone.outcome(Outcome::Tick);
    assert_eq!(phone.view.next_expiry(), None, "nothing wakes the loop");

    phone.now += 60_000;
    phone.outcome(Outcome::Tick);
    phone.view.window_shown(true, phone.now);
    let told = ["before it", msg::share_ended_camera()];
    let leaves = phone.now + i64::try_from(TOAST_LIFETIME.as_millis()).expect("it is short");
    for now in [phone.now, leaves - 1] {
        phone.now = now;
        phone.outcome(Outcome::Tick);
        assert_eq!(phone.notices(), told);
        assert_eq!(phone.view.next_expiry(), Some(leaves));
    }
    phone.now = leaves;
    phone.outcome(Outcome::Tick);
    assert!(phone.notices().is_empty(), "it is not said again");
}

/// The user pressed "Start camera" and left before it was on.
#[test]
fn a_camera_that_starts_behind_the_window_goes_off_too() {
    let mut phone = Phone::new();
    phone.sees_themselves();
    phone.turn(Command::StartCamera);
    phone.view.shown = false;
    assert_eq!(phone.kept(Vec::new()), [Effect::StopCameraPreview]);
    phone.is_live(FRONT);
    phone.sources.camera_preview = CameraPreviewState::Off;
    assert_eq!(phone.kept(Vec::new()), [stopped()]);
}

#[test]
fn the_own_camera_is_drawn_on_every_page_and_not_behind_another_application() {
    let mut phone = Phone::new();
    phone.sends();
    let drawn = |phone: &Phone| {
        let shown = shown_streams(&phone.view, &phone.sources);
        shown.iter().filter(|stream| stream.own).count()
    };
    assert_eq!(drawn(&phone), 1, "once on the page of the room");
    phone.view.view = View::Home;
    assert_eq!(drawn(&phone), 1);
    phone.view.shown = false;
    assert_eq!(drawn(&phone), 0);
}

#[test]
fn at_a_desk_nothing_of_it_happens() {
    let mut desk = Phone::new();
    desk.view.own_camera.phone = false;
    desk.turn(Command::ToggleStream(StreamSource::Camera));
    assert_eq!(desk.outcome(Outcome::ShareTargets(both())), []);
    assert_eq!(desk.own(), model::OwnCamera::default());
    assert!(
        !desk.turn(Command::StartCamera).is_empty(),
        "without a picture"
    );
    desk.is_live(FRONT);
    assert_eq!(desk.turn(Command::TurnCamera), []);
    desk.view.shown = false;
    assert_eq!(desk.kept(Vec::new()), []);
    desk.view.view = View::Home;
    desk.view.shown = true;
    assert_eq!(shown_streams(&desk.view, &desk.sources), []);
}
