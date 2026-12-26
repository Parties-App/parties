//! Video: what its commands ask of the engine, what the window does about
//! the answers, and what follows the room without a command.
//!
//! # Sharing
//!
//! A row of the Stream menu stops a share that runs, and asks what to share
//! otherwise. "Screen" opens the share dialog, which lists screens and
//! windows; "Camera" opens the camera menu, which lists cameras: a camera
//! is a stream of its own and never part of sharing a screen, and the two
//! can run at once. Either way the engine is asked what there is
//! ([`Effect::ListShareTargets`]). The dialog starts from the formats of the
//! Video and sharing page. "Share" hands the chosen source and the formats
//! chosen in it to the engine ([`Effect::Share`]), and keeps them as the
//! page's: the next share starts from what was chosen last.
//!
//! The shortcut "Share the active window" asks nothing: the engine shares
//! the window the user works in ([`Effect::ShareActiveWindow`]), as the
//! last share went out. Any screen share that runs is stopped by it, also
//! one of another window: a second press never puts a window on show the
//! user did not mean to.
//! The camera menu has no formats of its own: it shows
//! the two of the page, and the camera it starts is remembered as the
//! page's. The page is what the next share starts from: a change of it
//! never reaches a share that runs.
//!
//! # Watching
//!
//! Which streams the user watches is said in [`super::watched`], and what is
//! asked of the engine for them in [`super::wishes`].
//!
//! # Stills
//!
//! Which streams the window draws the still of is said in [`super::stills`].
//!
//! # What ends by itself
//!
//! A share goes into the room the user is in: when the room or the
//! connection is gone, the share dialog and the camera menu close
//! ([`stream_upkeep`]), and with them the streams of that room.

use parties_core::video::music_targets;
use parties_core::video::{Codec, MAX_SHARE_BITRATE, Scale};
use parties_core::{ShareKind as VideoKind, ShareSettings, ShareSource, ShareTargets, VideoError};
use parties_store::settings as stored;

use super::super::effect::Effect;
use super::super::limits::{MAX_SHARE_TARGETS, MAX_TARGET_TEXT_CHARS};
use super::super::source::{SessionKey, Sources};
use super::super::text::video_refused;
use super::super::view::{
    CameraPick, CameraTarget, MusicPick, MusicTarget, SharePick, ShareTarget, ViewState,
};
use super::watched::watched_upkeep;
use super::{front, save, voice};
use crate::commands::Command;
use crate::model::{MusicHeard, ShareKind, StreamSource, UserId};
use crate::msg;

/// The scale of a share as the engine names it.
const fn scale(scale: stored::ShareScale) -> Scale {
    match scale {
        stored::ShareScale::Source => Scale::Full,
        stored::ShareScale::ThreeQuarters => Scale::ThreeQuarters,
        stored::ShareScale::Half => Scale::Half,
        stored::ShareScale::Quarter => Scale::Quarter,
    }
}

/// The codec a share tries first. "Automatic" starts from the best one:
/// the engine goes down from it to what the encoders of this machine have
/// and every member of the room can decode.
const fn codec(choice: stored::CodecChoice) -> Codec {
    match choice {
        stored::CodecChoice::Automatic | stored::CodecChoice::Av1 => Codec::Av1,
        stored::CodecChoice::H265 => Codec::H265,
        stored::CodecChoice::H264 => Codec::H264,
    }
}

/// The bitrate of a screen share in bits a second, from the kbit/s the
/// Video and sharing page keeps.
fn share_bitrate(video: &stored::VideoSettings) -> u32 {
    video
        .share_bitrate_kbps
        .clamp(
            *stored::SHARE_BITRATE_RANGE.start(),
            *stored::SHARE_BITRATE_RANGE.end(),
        )
        .saturating_mul(1000)
        .min(MAX_SHARE_BITRATE)
}

/// The settings a screen or a window is shared with: the formats of the
/// dialog, and the bitrate of the Video and sharing page.
pub(super) fn share_settings(pick: &SharePick, video: &stored::VideoSettings) -> ShareSettings {
    ShareSettings {
        scale: scale(pick.scale),
        max_height: None,
        fps: pick.share_rate.fps(),
        bitrate_bps: share_bitrate(video),
        codec: codec(pick.codec),
        audio: pick.audio,
    }
}

/// The settings a window is shared with that is shared without the dialog:
/// those of the Video and sharing page, which are those chosen last.
fn last_settings(video: &stored::VideoSettings) -> ShareSettings {
    share_settings(&SharePick::new(ShareKind::Window, video), video)
}

/// The settings a camera is turned on with: the two formats of the Video
/// and sharing page, which the camera menu shows, and its codec. A camera
/// has the engine's own bitrate and no sound.
pub(super) fn camera_settings(video: &stored::VideoSettings) -> ShareSettings {
    ShareSettings {
        max_height: Some(video.camera_resolution.height()),
        fps: video.camera_frame_rate.fps(),
        codec: codec(video.codec),
        ..ShareSettings::camera()
    }
}

/// A text of the system, or of another program, as the share dialog keeps
/// it: without control characters, and no longer than a line of the
/// dialog shows.
pub(super) fn shown(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_control())
        .take(MAX_TARGET_TEXT_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The name of a program without the ending of its file.
fn program(name: &str) -> &str {
    let stem = name.len().saturating_sub(4);
    match name.get(stem..) {
        Some(ending) if stem > 0 && ending.eq_ignore_ascii_case(".exe") => &name[..stem],
        _ => name,
    }
}

/// What the share dialog says under the name of a screen: its size, and
/// that it is the main one: "3840 \u{d7} 2160, main".
fn screen_detail(width: u32, height: u32, main: bool) -> String {
    if main {
        msg::share_screen_main(width, height)
    } else {
        format!("{width} \u{d7} {height}")
    }
}

/// Puts what the engine listed into the share dialog. A source that was
/// listed before keeps its number, and the choice stays on it while it is
/// still there.
fn list_targets(pick: &mut SharePick, targets: ShareTargets) {
    let before = core::mem::take(&mut pick.targets);
    let mut last_id = pick.last_id;
    let mut listed: Vec<ShareTarget> = Vec::new();
    let mut add = |kind: ShareKind, title: &str, detail: String, source: ShareSource| {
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
        listed.push(ShareTarget {
            id,
            kind,
            title: shown(title),
            detail: shown(&detail),
            source,
        });
    };
    // The engine names and orders the screens: "Screen 1" is the main one,
    // the others follow from left to right. The line under the name says
    // how large the screen is, and which one is the main one.
    for screen in targets.screens {
        add(
            ShareKind::Screen,
            &screen.name,
            screen_detail(screen.width, screen.height, screen.primary),
            ShareSource::Screen { id: screen.id },
        );
    }
    for window in targets.windows {
        let source = ShareSource::Window {
            id: window.id,
            process_id: window.process_id,
        };
        // The application, and what its window shows.
        match window.process_name.as_deref().map(program) {
            Some(name) if !name.is_empty() => {
                add(ShareKind::Window, name, window.title.clone(), source);
            }
            _ => add(ShareKind::Window, &window.title, String::new(), source),
        }
    }
    // The cameras are not listed here: a camera is never part of sharing
    // a screen. A client without capture devices lists test patterns: the
    // one that stands for a screen is listed, the one that stands for a
    // camera is the camera menu's.
    for target in &targets.synthetic {
        let pattern = target.pattern;
        if pattern.kind != VideoKind::Screen {
            continue;
        }
        add(
            ShareKind::Screen,
            &target.name,
            msg::share_pattern(pattern.width, pattern.height, pattern.fps),
            ShareSource::Synthetic(pattern),
        );
    }
    pick.targets = listed;
    pick.withheld = targets.withheld;
    pick.last_id = last_id;
    // Until the user chose a tab, a screen share that has no screen to
    // list shows the windows instead of an empty grid (and the other way
    // around): never while its own tab has something, so a list that
    // arrives after the dialog opened does not take the tab away.
    if !pick.tab_chosen && pick.listed().next().is_none() {
        let other = match pick.tab {
            ShareKind::Window => ShareKind::Screen,
            ShareKind::Screen => ShareKind::Window,
        };
        if pick.targets.iter().any(|target| target.kind == other) {
            pick.tab = other;
        }
    }
    if pick.chosen().is_none() {
        pick.selected = pick.first_listed();
    }
}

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
    let mut add = |name: &str, source: ShareSource| {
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
            source,
        });
    };
    for camera in &targets.cameras {
        add(
            &camera.name,
            ShareSource::Camera {
                id: camera.id.clone(),
            },
        );
    }
    for target in &targets.synthetic {
        if target.pattern.kind == VideoKind::Camera {
            add(&target.name, ShareSource::Synthetic(target.pattern));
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

/// Puts what the engine listed into the music menu: everything the
/// computer plays first, then the applications that have a window
/// ([`music_targets`]). A source that was listed before keeps its number,
/// and the choice stays on it while it is still there; else it goes to
/// the first, which is the whole computer.
fn list_music(pick: &mut MusicPick, targets: &ShareTargets) {
    let before = core::mem::take(&mut pick.targets);
    let mut last_id = pick.last_id;
    let mut listed: Vec<MusicTarget> = Vec::new();
    for target in music_targets(targets) {
        if listed.len() >= MAX_SHARE_TARGETS {
            break;
        }
        let id = before
            .iter()
            .find(|known| known.source == target.source)
            .map_or_else(
                || {
                    last_id = last_id.wrapping_add(1);
                    last_id
                },
                |known| known.id,
            );
        listed.push(MusicTarget {
            id,
            name: shown(&target.name),
            source: target.source,
        });
    }
    pick.targets = listed;
    pick.last_id = last_id;
    pick.listed = true;
    if pick.chosen().is_none() {
        pick.selected = pick.targets.first().map(|target| target.id);
    }
}

/// The engine listed what can be shared: the share dialog takes its
/// screens and windows, the camera menu its cameras, the music menu the
/// applications, whichever is open.
pub(super) fn listed(view: &mut ViewState, sources: &Sources, targets: ShareTargets) {
    if let Some(pick) = &mut view.music {
        list_music(pick, &targets);
    }
    if let Some(pick) = &mut view.camera {
        list_cameras(
            pick,
            &targets,
            sources.client.settings.video.camera_device.as_deref(),
        );
    }
    if let Some(pick) = &mut view.share {
        list_targets(pick, targets);
    }
}

/// The row of the Stream menu for `source`: stop it when it is shared,
/// else ask what to share.
fn choose_share(view: &mut ViewState, sources: &Sources, source: StreamSource) -> Vec<Effect> {
    let Some((_, session)) = voice(view, sources) else {
        return Vec::new();
    };
    // Streams go to a voice room; outside one there is nothing to start.
    if !session.data.in_room() {
        return Vec::new();
    }
    let kind = match source {
        StreamSource::Screen => VideoKind::Screen,
        StreamSource::Camera => VideoKind::Camera,
        // Music counts from the moment it was asked for, like a share: a
        // second press stops it. Else "Music" opens the music menu, which
        // lists what plays sound on this computer.
        StreamSource::Music => {
            if session.data.music.is_some() {
                return vec![Effect::StopMusic {
                    session: session.key,
                }];
            }
            view.close_menus();
            view.share = None;
            view.camera = None;
            view.music = Some(MusicPick::default());
            return vec![Effect::ListShareTargets];
        }
    };
    // A share counts from the moment it was asked for: a second press
    // stops one that is still starting.
    if session.data.shares.contains(kind) {
        return vec![Effect::StopShare {
            session: session.key,
            kind,
        }];
    }
    view.close_menus();
    match kind {
        // "Screen" opens the share dialog on the screens, with the main
        // one chosen once they are listed. The windows are one tab away.
        VideoKind::Screen => {
            view.camera = None;
            view.music = None;
            view.share = Some(SharePick::new(
                ShareKind::Screen,
                &sources.client.settings.video,
            ));
        }
        // "Camera" opens the camera menu: a camera is a stream of its own
        // and is not chosen where a screen is.
        VideoKind::Camera => {
            view.share = None;
            view.music = None;
            view.camera = Some(CameraPick::default());
        }
    }
    vec![Effect::ListShareTargets]
}

/// The shortcut that shares the window the user works in: at once, or it
/// stops the screen share that runs or is starting.
fn share_active_window(view: &mut ViewState, sources: &Sources, now_ms: i64) -> Vec<Effect> {
    let session = voice(view, sources)
        .map(|(_, session)| session)
        .filter(|session| session.data.in_room());
    let Some(session) = session else {
        let why = video_refused(msg::failed_share_window(), &VideoError::NotInRoom);
        view.failed(why, now_ms);
        return Vec::new();
    };
    let key = session.key;
    if session.data.shares.contains(VideoKind::Screen) {
        return vec![Effect::StopShare {
            session: key,
            kind: VideoKind::Screen,
        }];
    }
    view.share = None;
    vec![Effect::ShareActiveWindow {
        session: key,
        settings: last_settings(&sources.client.settings.video),
    }]
}

/// "Share music": what is chosen in the music menu goes into the room.
fn start_music(view: &mut ViewState, sources: &Sources, now_ms: i64) -> Vec<Effect> {
    let Some(pick) = &view.music else {
        return Vec::new();
    };
    let Some((_, session)) = voice(view, sources) else {
        return Vec::new();
    };
    // Nothing is chosen yet: the menu stays, and says that it is looking.
    let Some(target) = pick.chosen() else {
        return Vec::new();
    };
    // The row of the Stream menu stops music that plays; the menu was
    // open while it started some other way.
    if session.data.music.is_some() {
        view.music = None;
        view.failed(msg::already_sharing_music(), now_ms);
        return Vec::new();
    }
    let source = target.source;
    view.music = None;
    vec![Effect::ShareMusic {
        session: session.key,
        source,
    }]
}

/// Whether `user` shares music into the room the user's voice is in, as
/// somebody else: music the user hears, and can turn down or mute.
fn music_heard(sources: &Sources, view: &ViewState, user: u64) -> Option<SessionKey> {
    let (_, session) = voice(view, sources)?;
    let data = &session.data;
    let room = data.own_room()?;
    (user != data.user_id
        && data.tracks.values().any(|track| {
            track.kind == parties_proto::v2::TrackKind::AuxAudio as i32
                && track.channel_id == room
                && track.user_id == user
        }))
    .then_some(session.key)
}

/// "Start camera": the chosen camera becomes a stream of the room, in the
/// formats of the Video and sharing page, and is remembered as the camera
/// of that page.
fn start_camera(view: &mut ViewState, sources: &Sources, now_ms: i64) -> Vec<Effect> {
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
    effects.push(Effect::Share {
        session: session.key,
        source,
        settings: camera_settings(&sources.client.settings.video),
    });
    effects
}

/// "Share": the chosen source goes into the room, as the dialog says, and
/// the formats of the dialog are remembered as those of the Video and
/// sharing page.
fn start_sharing(view: &mut ViewState, sources: &Sources, now_ms: i64) -> Vec<Effect> {
    let Some(pick) = &view.share else {
        return Vec::new();
    };
    let Some((_, session)) = voice(view, sources) else {
        return Vec::new();
    };
    // Nothing is chosen: the dialog stays.
    let Some(target) = pick.chosen() else {
        return Vec::new();
    };
    let source = target.source.clone();
    // The dialog lists screens and windows only: what it starts is the
    // screen share, whether or not a camera is on. A screen that is shared
    // already (the dialog was open while one started) is not started a
    // second time.
    if session.data.shares.contains(VideoKind::Screen) {
        view.failed(msg::already_sharing_screen(), now_ms);
        return Vec::new();
    }
    let settings = share_settings(pick, &sources.client.settings.video);
    let mut effects = save(sources, |settings| {
        let video = &mut settings.video;
        video.share_scale = pick.scale;
        video.share_frame_rate = pick.share_rate;
        video.codec = pick.codec;
        video.share_audio = pick.audio;
    });
    view.share = None;
    effects.push(Effect::Share {
        session: session.key,
        source,
        settings,
    });
    effects
}

/// Applies a command about video.
pub(super) fn route(
    view: &mut ViewState,
    sources: &Sources,
    command: Command,
    now_ms: i64,
) -> Vec<Effect> {
    match command {
        Command::ChooseShare(source) | Command::ToggleStream(source) => {
            choose_share(view, sources, source)
        }
        Command::ShareActiveWindow => share_active_window(view, sources, now_ms),
        Command::SetShareKind(kind) => {
            if let Some(pick) = &mut view.share {
                pick.tab_chosen = true;
                pick.show(kind);
            }
            Vec::new()
        }
        Command::SelectShareSource(id) => {
            if let Some(pick) = &mut view.share
                && pick.listed().any(|target| target.id == id)
            {
                pick.selected = Some(id);
            }
            Vec::new()
        }
        Command::SetShareWithAudio(on) => {
            if let Some(pick) = &mut view.share {
                pick.audio = on;
            }
            Vec::new()
        }
        Command::RefreshShareSources => {
            if view.share.is_some() {
                vec![Effect::ListShareTargets]
            } else {
                Vec::new()
            }
        }
        Command::StartSharing => start_sharing(view, sources, now_ms),
        Command::CancelShare => {
            view.share = None;
            Vec::new()
        }
        Command::SelectCamera(id) => {
            if let Some(pick) = &mut view.camera
                && pick.targets.iter().any(|target| target.id == id)
            {
                pick.selected = Some(id);
            }
            Vec::new()
        }
        Command::RefreshCameras => {
            if view.camera.is_some() {
                vec![Effect::ListShareTargets]
            } else {
                Vec::new()
            }
        }
        Command::StartCamera => start_camera(view, sources, now_ms),
        Command::CloseCameraMenu => {
            view.camera = None;
            Vec::new()
        }
        Command::SelectMusicSource(id) => {
            if let Some(pick) = &mut view.music
                && pick.targets.iter().any(|target| target.id == id)
            {
                pick.selected = Some(id);
            }
            Vec::new()
        }
        Command::RefreshMusicSources => {
            if view.music.is_some() {
                vec![Effect::ListShareTargets]
            } else {
                Vec::new()
            }
        }
        Command::StartMusic => start_music(view, sources, now_ms),
        Command::CloseMusicMenu => {
            view.music = None;
            Vec::new()
        }
        Command::SetMusicMuted(UserId(user), muted) => {
            // The music of a member of the user's room, for this user
            // alone: not the user's own, which is not played back to them.
            match music_heard(sources, view, user) {
                Some(session) => vec![Effect::SetMusicMuted {
                    session,
                    user,
                    muted,
                }],
                None => Vec::new(),
            }
        }
        Command::SetMusicVolume(UserId(user), percent) => {
            let Some(session) = music_heard(sources, view, user) else {
                return Vec::new();
            };
            let percent = percent.clamp(0, MusicHeard::VOLUME_MAX);
            if percent == super::volume_percent(sources.audio.music(session, user).volume) {
                return Vec::new();
            }
            vec![Effect::SetMusicVolume {
                session,
                user,
                volume: percent as f32 / 100.0,
            }]
        }
        Command::SetShareDiagnostics(source) => {
            // Only a share of the user that runs has a card, and only
            // over the tiles: a watched stream has the card of its own.
            view.share_diagnostics = source.and_then(video_kind).filter(|kind| {
                view.watched.is_empty()
                    && front(view, sources).is_some_and(|(_, session)| {
                        session.data.in_room() && session.data.shares.get(*kind).is_some()
                    })
            });
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// What ends by itself: the watched streams that are no longer shared into
/// the room the user is in ([`watched_upkeep`]), the card of a share that
/// ended, and the share dialog and the camera menu when the user's voice is
/// in no room to share into.
pub fn stream_upkeep(view: &mut ViewState, sources: &Sources) {
    watched_upkeep(view, sources);
    // The share dialog and the camera menu are for the room the user's
    // voice is in, whichever party is in front.
    let room = voice(view, sources)
        .map(|(_, session)| &session.data)
        .filter(|data| data.in_room());
    if room.is_none() {
        view.share = None;
        view.camera = None;
        view.music = None;
    }
    // The card of a share closes with the share.
    if let Some(kind) = view.share_diagnostics
        && room.is_none_or(|data| data.shares.get(kind).is_none())
    {
        view.share_diagnostics = None;
    }
}

/// What a kind of stream of the window is to the engine; `None` for
/// music, which is no video.
pub(super) const fn video_kind(source: StreamSource) -> Option<VideoKind> {
    match source {
        StreamSource::Screen => Some(VideoKind::Screen),
        StreamSource::Camera => Some(VideoKind::Camera),
        StreamSource::Music => None,
    }
}

#[cfg(test)]
mod tests {
    use parties_core::video::{CameraTarget, ScreenTarget, WindowTarget};
    use parties_core::{SyntheticPattern, SyntheticTarget};

    use super::*;

    fn pick(tab: ShareKind) -> SharePick {
        SharePick::new(tab, &stored::VideoSettings::default())
    }

    fn desktop() -> ShareTargets {
        ShareTargets {
            // As the engine lists them: named, the main one first.
            screens: vec![
                ScreenTarget {
                    id: 11,
                    name: "Screen 1".to_owned(),
                    width: 3840,
                    height: 2160,
                    primary: true,
                },
                ScreenTarget {
                    id: 12,
                    name: "Screen 2".to_owned(),
                    width: 1920,
                    height: 1080,
                    primary: false,
                },
            ],
            windows: vec![
                WindowTarget {
                    id: 21,
                    title: "parties, main.rs".to_owned(),
                    process_name: Some("Tern.EXE".to_owned()),
                    process_id: 400,
                },
                WindowTarget {
                    id: 22,
                    title: "Untitled".to_owned(),
                    process_name: None,
                    process_id: 401,
                },
            ],
            cameras: vec![CameraTarget {
                id: "usb#cam".to_owned(),
                name: "Integrated camera".to_owned(),
            }],
            ..ShareTargets::default()
        }
    }

    fn titles(pick: &SharePick) -> Vec<(ShareKind, &str, &str)> {
        pick.targets
            .iter()
            .map(|target| (target.kind, target.title.as_str(), target.detail.as_str()))
            .collect()
    }

    #[test]
    fn a_screen_the_program_may_not_record_is_said_until_it_may() {
        let mut pick = pick(ShareKind::Screen);
        list_targets(
            &mut pick,
            ShareTargets {
                withheld: true,
                ..ShareTargets::default()
            },
        );
        assert!(pick.withheld);
        assert_eq!(pick.selected, None);
        list_targets(&mut pick, desktop());
        assert!(!pick.withheld);
        assert!(pick.selected.is_some());
    }

    #[test]
    fn what_the_engine_lists_is_what_the_dialog_lists() {
        let mut pick = pick(ShareKind::Window);
        list_targets(&mut pick, desktop());
        assert_eq!(
            titles(&pick),
            [
                // By name, with the size, and the main one marked: never
                // the name of a device.
                (ShareKind::Screen, "Screen 1", "3840 \u{d7} 2160, main"),
                (ShareKind::Screen, "Screen 2", "1920 \u{d7} 1080"),
                (ShareKind::Window, "Tern", "parties, main.rs"),
                (ShareKind::Window, "Untitled", ""),
                // The camera of the desk is not among them: it is the
                // camera menu's.
            ]
        );
        // The dialog opened on its windows, and chose the first.
        assert_eq!(pick.tab, ShareKind::Window);
        assert_eq!(
            pick.chosen().map(|target| &target.source),
            Some(&ShareSource::Window {
                id: 21,
                process_id: 400
            })
        );
    }

    #[test]
    fn a_source_keeps_its_number_and_the_choice_when_it_is_listed_again() {
        let mut pick = pick(ShareKind::Window);
        list_targets(&mut pick, desktop());
        let untitled = pick.targets[3].id;
        pick.selected = Some(untitled);

        // The first window closed, and a new one opened in front.
        let mut again = desktop();
        again.windows.remove(0);
        again.windows.insert(
            0,
            WindowTarget {
                id: 30,
                title: "New".to_owned(),
                process_name: Some("new".to_owned()),
                process_id: 9,
            },
        );
        list_targets(&mut pick, again);
        assert_eq!(pick.selected, Some(untitled));
        assert_eq!(
            pick.chosen().map(|target| target.title.as_str()),
            Some("Untitled")
        );
        let ids: Vec<u32> = pick.targets.iter().map(|target| target.id).collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "{ids:?}");

        // The chosen window closed: the choice goes to the first one left.
        let mut gone = desktop();
        gone.windows.truncate(1);
        list_targets(&mut pick, gone);
        assert_eq!(
            pick.chosen().map(|target| target.title.as_str()),
            Some("Tern")
        );
    }

    #[test]
    fn a_client_without_windows_opens_on_its_screens_until_the_user_chooses() {
        let patterns = || ShareTargets {
            synthetic: vec![
                SyntheticTarget {
                    name: "Test pattern".to_owned(),
                    pattern: SyntheticPattern {
                        kind: VideoKind::Screen,
                        width: 1280,
                        height: 720,
                        fps: 30,
                        detail: 0,
                    },
                },
                SyntheticTarget {
                    name: "Test pattern (camera)".to_owned(),
                    pattern: SyntheticPattern {
                        kind: VideoKind::Camera,
                        width: 640,
                        height: 360,
                        fps: 30,
                        detail: 0,
                    },
                },
            ],
            ..ShareTargets::default()
        };
        let mut shared = pick(ShareKind::Window);
        list_targets(&mut shared, patterns());
        assert_eq!(shared.tab, ShareKind::Screen);
        // The pattern that stands for a camera is the camera menu's.
        assert_eq!(
            titles(&shared),
            [(ShareKind::Screen, "Test pattern", "1280 \u{d7} 720, 30 fps")]
        );
        assert!(shared.chosen().is_some());

        // A tab the user chose stays, empty or not.
        let mut chosen = pick(ShareKind::Window);
        chosen.tab_chosen = true;
        list_targets(&mut chosen, patterns());
        assert_eq!(chosen.tab, ShareKind::Window);
        assert_eq!(chosen.chosen(), None);
    }

    #[test]
    fn the_camera_menu_lists_the_cameras_and_chooses_the_one_used_last() {
        let two = || ShareTargets {
            cameras: vec![
                CameraTarget {
                    id: "usb#cam".to_owned(),
                    name: "Integrated camera".to_owned(),
                },
                CameraTarget {
                    id: "usb#other".to_owned(),
                    name: "USB\u{7} camera".to_owned(),
                },
            ],
            ..desktop()
        };
        let names = |pick: &CameraPick| -> Vec<String> {
            pick.targets
                .iter()
                .map(|target| target.name.clone())
                .collect()
        };
        // Nothing remembered: the first camera. The screens and the
        // windows of the desk are not cameras.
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
            CameraTarget {
                id: "usb#new".to_owned(),
                name: "New camera".to_owned(),
            },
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
                ..desktop()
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
                    .map(|id| CameraTarget {
                        id: format!("cam#{id}"),
                        name: "c".repeat(500),
                    })
                    .collect(),
                ..ShareTargets::default()
            },
            None,
        );
        assert_eq!(many.targets.len(), MAX_SHARE_TARGETS);
        assert_eq!(many.targets[0].name.chars().count(), MAX_TARGET_TEXT_CHARS);
    }

    #[test]
    fn the_list_and_its_texts_are_bounded() {
        let mut many = ShareTargets::default();
        for id in 0..1000_u64 {
            many.windows.push(WindowTarget {
                id,
                title: format!("{}\u{7}\n{}", "t".repeat(500), id),
                process_name: Some(format!("{}.exe", "p".repeat(500))),
                process_id: 1,
            });
        }
        let mut pick = pick(ShareKind::Window);
        list_targets(&mut pick, many);
        assert_eq!(pick.targets.len(), MAX_SHARE_TARGETS);
        for target in &pick.targets {
            assert_eq!(target.title.chars().count(), MAX_TARGET_TEXT_CHARS);
            assert_eq!(target.detail.chars().count(), MAX_TARGET_TEXT_CHARS);
            assert!(!target.detail.contains(char::is_control));
        }
    }

    #[test]
    fn the_name_of_a_program_loses_the_ending_of_its_file() {
        assert_eq!(program("Tern.exe"), "Tern");
        assert_eq!(program("TERN.EXE"), "TERN");
        assert_eq!(program("tern"), "tern");
        assert_eq!(program(".exe"), ".exe");
        assert_eq!(program(""), "");
        // A name that is not ASCII is not cut in the middle of a letter.
        assert_eq!(program("\u{44f}\u{44f}\u{44f}"), "\u{44f}\u{44f}\u{44f}");
        assert_eq!(program("\u{44f}.exe"), "\u{44f}");
    }

    #[test]
    fn a_share_starts_with_the_formats_of_the_dialog_and_a_camera_with_the_pages() {
        let mut video = stored::VideoSettings {
            share_bitrate_kbps: 6000,
            ..stored::VideoSettings::default()
        };
        let mut pick = pick(ShareKind::Window);
        pick.scale = stored::ShareScale::Half;
        pick.share_rate = stored::FrameRate::Fps30;
        pick.codec = stored::CodecChoice::H264;
        pick.audio = false;
        assert_eq!(
            share_settings(&pick, &video),
            ShareSettings {
                scale: Scale::Half,
                max_height: None,
                fps: 30,
                bitrate_bps: 6_000_000,
                codec: Codec::H264,
                audio: false,
            }
        );
        // A camera has the two formats and the codec of the page: the
        // dialog of a screen says nothing about it.
        video.camera_resolution = stored::CameraResolution::P1080;
        video.camera_frame_rate = stored::FrameRate::Fps15;
        video.codec = stored::CodecChoice::Automatic;
        video.share_audio = true;
        assert_eq!(
            camera_settings(&video),
            ShareSettings {
                scale: Scale::Full,
                max_height: Some(1080),
                fps: 15,
                bitrate_bps: ShareSettings::camera().bitrate_bps,
                codec: Codec::Av1,
                // A camera is shared without sound, whatever the switch
                // of the page says.
                audio: false,
            }
        );
        // A bitrate on record that is out of range is brought into it.
        video.share_bitrate_kbps = u32::MAX;
        assert_eq!(share_settings(&pick, &video).bitrate_bps, MAX_SHARE_BITRATE);
    }
}
