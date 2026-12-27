//! What the window shows of how the user hears: the values of the sliders,
//! and on a phone the ways the sound of a voice room can go.

use parties_core::CallDeviceKind;

use super::super::route::shown;
use super::super::source::Sources;
use super::super::view::ViewState;
use crate::model::{SoundWay, SoundWayKind, VoiceSettings};

/// The sensitivity of the input gate in dB, as its slider holds it: the
/// engine has it as a position on the meter, whose floor is -60 dB.
pub(in crate::live) fn sensitivity_db(position: f32) -> i32 {
    let floor = VoiceSettings::METER_FLOOR_DB as f32;
    (position.clamp(0.0, 1.0) * -floor + floor).round() as i32
}

/// A volume in percent, as its slider holds it: the engine has 1 for the
/// sound as it is.
pub(in crate::live) fn volume_percent(volume: f32) -> i32 {
    (volume.max(0.0) * 100.0).round() as i32
}

/// The ways a phone can be heard by: its own two, then what is connected, in
/// the order of the system. What was connected while the menu of them is open
/// comes last. A computer says of no device what it is for a call, and has
/// none.
pub(in crate::live) fn sound_ways(sources: &Sources, view: &ViewState) -> Vec<SoundWay> {
    let output = &sources.audio.output;
    let way = |device: &parties_core::DeviceInfo| {
        let kind = device.kind?;
        // The backend calls a device without a name by what it is.
        let is_named = device.name != kind.label();
        let kind = way_kind(kind);
        let is_connected = !matches!(kind, SoundWayKind::Ear | SoundWayKind::Speaker);
        let name = (is_named && is_connected).then(|| shown(&device.name));
        Some(SoundWay {
            device: device.id.0.clone(),
            kind,
            name: name.filter(|name| !name.is_empty()),
            used: output.used.as_ref() == Some(&device.id),
        })
    };
    let mut ways: Vec<SoundWay> = output.devices.iter().filter_map(way).collect();
    ways.sort_by_key(|way| match way.kind {
        SoundWayKind::Ear => (0, None),
        SoundWayKind::Speaker => (1, None),
        _ if view.sound.is_new(&way.device) => (3, None),
        _ => (2, view.sound.place(&way.device)),
    });
    ways
}

const fn way_kind(kind: CallDeviceKind) -> SoundWayKind {
    match kind {
        CallDeviceKind::Earpiece => SoundWayKind::Ear,
        CallDeviceKind::Speaker => SoundWayKind::Speaker,
        CallDeviceKind::Wired | CallDeviceKind::Usb => SoundWayKind::Cable,
        CallDeviceKind::Bluetooth | CallDeviceKind::HearingAid => SoundWayKind::Bluetooth,
        CallDeviceKind::Other => SoundWayKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use parties_core::DeviceId;

    use super::super::super::testing::{NOW, one_party, phone_device};
    use super::super::project;
    use super::*;

    fn listed(devices: &[(CallDeviceKind, &str, &str)]) -> Sources {
        let mut sources = one_party();
        sources.audio.output.devices = devices
            .iter()
            .map(|(kind, id, name)| phone_device(*kind, id, name))
            .collect();
        sources
    }

    #[test]
    fn the_phones_own_ways_come_first_and_have_no_name_of_the_system() {
        let view = ViewState::new(true, "Mila");
        let mut sources = listed(&[
            (CallDeviceKind::Bluetooth, "bluetooth:Beans", "Beans\u{7}"),
            (CallDeviceKind::Speaker, "speaker", "Lautsprecher"),
            (CallDeviceKind::Usb, "usb", "USB headset"),
            (CallDeviceKind::Earpiece, "earpiece", "Receiver"),
        ]);
        sources.audio.output.used = Some(DeviceId::new("speaker"));
        let ways = project(&sources, &view, NOW).me.sound_ways;
        let of = |way: &SoundWay| (way.kind, way.name.clone(), way.used);
        assert_eq!(
            ways.iter().map(of).collect::<Vec<_>>(),
            [
                (SoundWayKind::Ear, None, false),
                (SoundWayKind::Speaker, None, true),
                (SoundWayKind::Bluetooth, Some("Beans".to_owned()), false),
                // One the backend had to name itself has no name.
                (SoundWayKind::Cable, None, false),
            ]
        );
    }

    #[test]
    fn a_computer_has_no_ways() {
        let mut sources = listed(&[(CallDeviceKind::Speaker, "a", "Desk")]);
        sources.audio.output.devices[0].kind = None;
        assert_eq!(sound_ways(&sources, &ViewState::new(true, "Mila")), []);
    }

    #[test]
    fn what_is_connected_while_the_menu_is_open_comes_last() {
        let first = (CallDeviceKind::Bluetooth, "bluetooth:First", "First");
        let second = (CallDeviceKind::Wired, "wired:Second", "Second");
        let own = (CallDeviceKind::Earpiece, "earpiece", "Earpiece");
        let mut view = ViewState::new(true, "Mila");
        view.sound
            .menu_opens(&sound_ways(&listed(&[own, first]), &view));
        // The system lists it before the other.
        let names = |view: &ViewState| {
            let ways = sound_ways(&listed(&[own, second, first]), view);
            ways.iter()
                .filter_map(|way| way.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&view), ["First", "Second"]);
        view.sound.menu_opens(&[]);
        assert_eq!(names(&ViewState::new(true, "Mila")), ["Second", "First"]);
    }
}
