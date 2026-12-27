//! What of the engine's audio waits for nothing: the engine takes what is
//! wanted, and its state says when the devices followed.

use parties_core::{DeviceChoice, DeviceId, Engine};

use super::super::effect::RoomSound;

pub(super) fn set_device(engine: &Engine, is_input: bool, device: Option<String>) {
    let choice = match device {
        Some(id) => DeviceChoice::Specific(DeviceId::new(id)),
        None => DeviceChoice::Default,
    };
    if is_input {
        engine.audio().set_input_device(choice);
    } else {
        engine.audio().set_output_device(choice);
    }
}

/// How the user hears the voice room they are in.
pub(super) fn hear_room(engine: &Engine, sound: RoomSound) {
    let audio = engine.audio();
    match sound {
        RoomSound::On(device) => audio.hear_the_room_on(DeviceId::new(device)),
        RoomSound::StreamOpened => audio.opened_a_stream(),
        RoomSound::StreamClosed => audio.closed_the_stream(),
    }
}
