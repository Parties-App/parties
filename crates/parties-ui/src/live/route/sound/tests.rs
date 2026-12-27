//! The menu of the ways a phone is heard by, the choice, and what the engine
//! is told of a stream, on sources made by hand.

use std::time::Duration;

use parties_core::{CallDeviceKind, DisconnectReason, ShareKind as VideoKind};

use super::super::super::effect::Outcome;
use super::super::super::testing::{
    JONAS, LOBBY, ME, NOW, data, in_lobby, one_party, phone_device, stream, table,
};
use super::super::{route, settle, stream_upkeep};
use super::*;
use crate::commands::Command;
use crate::model::{RoomId, StreamSource, UserId, View};

const EAR: &str = "earpiece";
const SPEAKER: &str = "speaker";

/// A phone in the Lobby, where Jonas shares his screen and his camera.
fn phone() -> (ViewState, Sources) {
    let mut sources = one_party();
    in_lobby(
        data(&mut sources),
        vec![(VideoKind::Camera, 3)],
        vec![
            stream(1, JONAS, VideoKind::Screen),
            stream(2, JONAS, VideoKind::Camera),
        ],
    );
    sources.audio.output.devices = vec![
        phone_device(CallDeviceKind::Speaker, SPEAKER, "Speaker"),
        phone_device(CallDeviceKind::Earpiece, EAR, "Earpiece"),
    ];
    let mut view = ViewState::new(true, "Mila");
    view.front = Some(1);
    (view, sources)
}

fn go(view: &mut ViewState, sources: &Sources, command: Command) -> Vec<Effect> {
    route(view, sources, command, NOW)
}

/// What a turn of the driver tells the engine after `command`.
fn told(view: &mut ViewState, sources: &Sources, command: Command) -> Option<RoomSound> {
    go(view, sources, command);
    turn(view, sources)
}

fn turn(view: &mut ViewState, sources: &Sources) -> Option<RoomSound> {
    stream_upkeep(view, sources);
    watching_upkeep(view, sources).map(|effect| match effect {
        Effect::RoomSound(sound) => sound,
        other => panic!("{other:?}"),
    })
}

fn watch(owner: u64, source: StreamSource) -> Command {
    Command::WatchStream(UserId(owner), source)
}

#[test]
fn the_menu_opens_in_a_room_and_on_the_way_into_one() {
    let (mut view, mut sources) = phone();
    let effects = go(&mut view, &sources, Command::OpenSoundMenu);
    assert_eq!(effects, [Effect::RefreshDevices]);
    assert_eq!(view.open_menu, Some(VoiceBlockMenu::Sound));
    // Asked for twice it stays.
    go(&mut view, &sources, Command::OpenSoundMenu);
    assert_eq!(view.open_menu, Some(VoiceBlockMenu::Sound));

    data(&mut sources).voice_states = parties_core::Table::default();
    view.open_menu = None;
    go(&mut view, &sources, Command::OpenSoundMenu);
    assert_eq!(view.open_menu, None, "there is no room to hear");
    go(&mut view, &sources, Command::JoinRoom(RoomId(LOBBY)));
    go(&mut view, &sources, Command::OpenSoundMenu);
    assert_eq!(view.open_menu, Some(VoiceBlockMenu::Sound));
}

#[test]
fn no_menu_opens_where_there_is_nothing_to_choose_or_a_moderator_holds_the_sound_off() {
    type Change = fn(&mut Sources);
    let changes: [Change; 4] = [
        |sources| sources.audio.output.devices.truncate(1),
        // As on a computer.
        |sources| {
            for device in &mut sources.audio.output.devices {
                device.kind = None;
            }
        },
        |sources| {
            let data = data(sources);
            let mut own = data.own().clone();
            own.server_deafened = true;
            data.members = table(vec![own], |member| member.user_id);
        },
        |sources| data(sources).connection = away(),
    ];
    for (index, change) in changes.into_iter().enumerate() {
        let (mut view, mut sources) = phone();
        change(&mut sources);
        let effects = go(&mut view, &sources, Command::OpenSoundMenu);
        assert_eq!((view.open_menu, effects), (None, Vec::new()), "{index}");
    }
}

fn away() -> ConnectionState {
    ConnectionState::Reconnecting {
        attempt: 1,
        retry_in: Duration::ZERO,
    }
}

#[test]
fn the_menu_goes_with_the_room_it_was_about() {
    let (mut view, sources) = phone();
    go(&mut view, &sources, Command::OpenSoundMenu);
    go(&mut view, &sources, Command::JoinRoom(RoomId(LOBBY)));
    assert_eq!(view.open_menu, Some(VoiceBlockMenu::Sound), "the same room");
    go(&mut view, &sources, Command::LeaveRoom);
    assert_eq!(view.open_menu, None);

    go(&mut view, &sources, Command::OpenSoundMenu);
    let left = Outcome::LeftRoom {
        session: sources.sessions[0].key,
        room: "Lobby".to_owned(),
        to: Some(60),
        cause: parties_core::LeaveCause::Moved,
        shares: Vec::new(),
    };
    settle(&mut view, &sources, left, NOW);
    assert_eq!(view.open_menu, None);
}

#[test]
fn a_choice_goes_to_the_engine_and_not_into_the_settings() {
    let (mut view, sources) = phone();
    let choice = Command::HearRoomOn(SPEAKER.to_owned());
    assert_eq!(
        go(&mut view, &sources, choice),
        [Effect::RoomSound(RoomSound::On(SPEAKER.to_owned()))]
    );
    let gone = Command::HearRoomOn("bluetooth:Beans".to_owned());
    assert_eq!(go(&mut view, &sources, gone), []);
}

#[test]
fn the_engine_hears_of_a_stream_once_as_it_is_opened_and_once_as_it_is_left() {
    let (mut view, mut sources) = phone();
    assert_eq!(turn(&mut view, &sources), None);
    let opened = Some(RoomSound::StreamOpened);
    let screen = watch(JONAS, StreamSource::Screen);
    assert_eq!(told(&mut view, &sources, screen.clone()), opened);
    // Filled, shrunk, looked away from, and a second press on its tile.
    for command in [
        Command::SetStreamFullscreen(Some((UserId(JONAS), StreamSource::Screen))),
        Command::SetStreamFullscreen(None),
        Command::ShowChat,
        Command::ShowView(View::Home),
        screen,
    ] {
        view.front = Some(1);
        assert_eq!(
            told(&mut view, &sources, command.clone()),
            None,
            "{command:?}"
        );
    }
    let camera = watch(JONAS, StreamSource::Camera);
    assert_eq!(told(&mut view, &sources, camera.clone()), opened);
    // Its track is another one after the sharer had a hiccup.
    in_lobby(
        data(&mut sources),
        Vec::new(),
        vec![stream(9, JONAS, VideoKind::Camera)],
    );
    assert_eq!(turn(&mut view, &sources), None);
    let closed = Some(RoomSound::StreamClosed);
    assert_eq!(told(&mut view, &sources, Command::CloseStream), closed);

    // The sharer ends it.
    assert_eq!(told(&mut view, &sources, camera), opened);
    in_lobby(data(&mut sources), Vec::new(), Vec::new());
    assert_eq!(turn(&mut view, &sources), closed);
    assert_eq!(turn(&mut view, &sources), None);
}

/// What the first of several is says nothing of a phone, which has never two.
/// On a computer the engine is told all of this and moves nothing: none of its
/// devices is an ear (`a_computer_hears_everything_where_its_settings_say` of
/// `parties-core`).
#[test]
fn at_a_desk_the_first_stream_of_the_canvas_is_what_the_engine_hears_of() {
    let (mut view, mut sources) = phone();
    for device in &mut sources.audio.output.devices {
        device.kind = None;
    }
    let screen = (UserId(JONAS), StreamSource::Screen);
    let camera = (UserId(JONAS), StreamSource::Camera);
    let opened = Some(RoomSound::StreamOpened);
    let closed = Some(RoomSound::StreamClosed);
    for (command, expected) in [
        (Command::AddStream(screen), opened.clone()),
        (Command::AddStream(camera), None),
        (Command::SetStreamFullscreen(Some(camera)), None),
        // The one behind it is the first now, and was not.
        (Command::LeaveStream(screen), opened.clone()),
        (Command::AddStream(screen), None),
        (Command::PopOutStream(screen), None),
        (Command::LeaveStream(camera), closed.clone()),
        (Command::ReturnStream(screen), opened),
        (Command::CloseStream, closed),
    ] {
        let what = format!("{command:?}");
        assert_eq!(told(&mut view, &sources, command), expected, "{what}");
    }
}

#[test]
fn nobody_opens_their_own_stream() {
    let (mut view, sources) = phone();
    let own = watch(ME, StreamSource::Camera);
    assert_eq!(told(&mut view, &sources, own), None);
    assert!(!view.watched.is_empty());
}

#[test]
fn a_connection_that_comes_back_neither_ends_nor_opens_a_stream() {
    for comes_back in [true, false] {
        let (mut view, mut sources) = phone();
        told(&mut view, &sources, watch(JONAS, StreamSource::Screen));
        data(&mut sources).connection = away();
        assert_eq!(turn(&mut view, &sources), None);
        assert_eq!(turn(&mut view, &sources), None);
        // Back, and watching nothing by itself; or lost for good.
        data(&mut sources).connection = if comes_back {
            ConnectionState::Connected
        } else {
            ConnectionState::Disconnected(DisconnectReason::Local)
        };
        let closed = Some(RoomSound::StreamClosed);
        assert_eq!(turn(&mut view, &sources), closed, "{comes_back}");
        assert_eq!(turn(&mut view, &sources), None);
    }
}
