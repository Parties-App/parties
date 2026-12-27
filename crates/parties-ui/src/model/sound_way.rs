//! The ways a phone can be heard by in a voice room: its own two, and what is
//! connected to it.

use crate::msg;

/// What a way is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundWayKind {
    /// What the user holds to the ear.
    Ear,
    Speaker,
    /// Headphones or a headset on a cable.
    Cable,
    Bluetooth,
    /// Something else the system offers for a call.
    Other,
}

/// A device the voice room can be heard on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundWay {
    /// What a choice names it by.
    pub device: String,
    pub kind: SoundWayKind,
    /// As the system has it, if it has one: shown, never interpreted. Those of
    /// the phone itself have none here.
    pub name: Option<String>,
    /// The sound goes there now.
    pub used: bool,
}

impl SoundWay {
    /// What the way is called: the phone's own two by our words, and what is
    /// connected by its own name if it has one.
    pub fn label(&self) -> &str {
        match (self.kind, &self.name) {
            (SoundWayKind::Ear, _) => msg::phone_sound_ear(),
            (SoundWayKind::Speaker, _) => msg::phone_sound_speaker(),
            (_, Some(name)) => name,
            (SoundWayKind::Cable, None) => msg::phone_sound_cable(),
            (SoundWayKind::Bluetooth, None) => msg::phone_sound_bluetooth(),
            (SoundWayKind::Other, None) => msg::phone_sound_other(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phone_goes_by_our_words_and_what_is_connected_by_its_own_name() {
        let label = |kind, name: Option<&str>| {
            let way = SoundWay {
                device: "a".to_owned(),
                kind,
                name: name.map(str::to_owned),
                used: false,
            };
            way.label().to_owned()
        };
        let own = Some("Receiver");
        assert_eq!(label(SoundWayKind::Ear, own), "Phone");
        assert_eq!(label(SoundWayKind::Speaker, own), "Speaker");
        for (kind, words) in [
            (SoundWayKind::Cable, "Headphones"),
            (SoundWayKind::Bluetooth, "Bluetooth headset"),
            (SoundWayKind::Other, "Another device"),
        ] {
            assert_eq!(label(kind, None), words);
            assert_eq!(label(kind, Some("Beans")), "Beans");
        }
    }
}
